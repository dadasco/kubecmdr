//! One engine owner per GPUI window. Dropping a subscription aborts its producer.
use gpui_pods::inventory::related::Projection;
use gpui_pods::live_protocol::{FeedFailure, Packet, Payload};
use gpui_pods::{live_protocol::Pages, resources::Kind};
use kubecmdr_core::{Command, SessionId, Subscription};
use kubecmdr_engine::Engine;
use kubecmdr_local::{LocalHost, Profile};
use serde_json::Value;
use std::sync::Arc;

pub fn timestamp(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S %:z")
                .to_string()
        })
        .unwrap_or_default()
}
#[derive(Clone)]
pub struct Host(Arc<Session>, std::rc::Rc<tokio::runtime::Runtime>);
struct Session {
    local: LocalHost,
    engine: Engine,
    owner: SessionId,
    #[cfg(feature = "volume-browser")]
    volumes: std::sync::Mutex<std::collections::HashSet<String>>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.engine.expire(self.owner)
    }
}
pub struct Stream {
    rx: async_channel::Receiver<Result<Packet, FeedFailure>>,
    worker: tokio::task::JoinHandle<()>,
}
impl Drop for Stream {
    fn drop(&mut self) {
        self.worker.abort()
    }
}
impl Stream {
    pub async fn next(&mut self) -> Option<Packet> {
        self.next_result().await.ok()
    }
    pub async fn next_result(&mut self) -> Result<Packet, FeedFailure> {
        self.rx
            .recv()
            .await
            .unwrap_or_else(|_| Err(FeedFailure::interrupted()))
    }
}
impl Host {
    #[cfg(feature = "volume-browser")]
    pub fn track_volume(&self, handle: &str, active: bool) {
        let mut handles = self.0.volumes.lock().unwrap();
        if active {
            handles.insert(handle.to_owned());
        } else {
            handles.remove(handle);
        }
    }
    #[cfg(feature = "volume-browser")]
    pub fn finish_volumes(&self) {
        let handles = std::mem::take(&mut *self.0.volumes.lock().unwrap());
        if handles.is_empty() {
            return;
        }
        // GPUI allows only 200 ms for async quit observers. Keep Tokio alive
        // synchronously at final exit for the supervisor's 15-second cleanup
        // window. Run all releases concurrently under one shared deadline.
        self.1.block_on(async {
            let mut work = tokio::task::JoinSet::new();
            for handle in handles {
                let state = self.0.clone();
                work.spawn(async move {
                    let _ = state
                        .engine
                        .call(
                            state.owner,
                            Command::EndVolume {
                                handle: handle.into(),
                            },
                        )
                        .await;
                });
            }
            let _ = tokio::time::timeout(std::time::Duration::from_secs(16), async {
                while work.join_next().await.is_some() {}
            })
            .await;
        });
    }
    pub fn new() -> Result<Self, ()> {
        let home = std::env::home_dir().ok_or(())?;
        Self::at(&home)
    }
    fn at(home: &std::path::Path) -> Result<Self, ()> {
        let mut local = LocalHost::new(Profile::Desktop, home).map_err(|_| ())?;
        if let Some(json) = option_env!("KUBECMDR_DESKTOP_OAUTH_JSON") {
            local = local.with_desktop_client(json)
        }
        let engine = Engine::default();
        #[cfg(feature = "volume-browser")]
        let policy = {
            let profile = Profile::Desktop.load(home).map_err(|_| ())?;
            let image = profile
                .volume_helper_image
                .as_deref()
                .map(kubecmdr_engine::HelperImage::parse)
                .transpose()
                .map_err(|_| ())?
                .unwrap_or_default();
            kubecmdr_engine::VolumePolicy::Local { image }
        };
        #[cfg(not(feature = "volume-browser"))]
        let policy = kubecmdr_engine::VolumePolicy::Disabled;
        let owner = engine.register_with_desktop_options(
            local.registry().map_err(|_| ())?,
            cfg!(feature = "yaml-edits"),
            cfg!(feature = "pod-files"),
            policy,
            cfg!(feature = "port-forwards"),
        );
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|_| ())?;
        Ok(Self(
            Arc::new(Session {
                engine,
                #[cfg(feature = "volume-browser")]
                volumes: Default::default(),
                owner,
                local,
            }),
            std::rc::Rc::new(runtime),
        ))
    }
    async fn invoke(&self, command: Value) -> Result<kubecmdr_core::Reply, String> {
        let request: Command = serde_json::from_value(command).map_err(|_| String::new())?;
        #[cfg(feature = "yaml-edits")]
        let validation = match request {
            Command::ReviewYaml { .. } => Some(true),
            Command::ApplyYaml { .. } => Some(false),
            _ => None,
        };
        let editing = cfg!(feature = "yaml-edits")
            && matches!(
                request,
                Command::BeginYaml { .. }
                    | Command::ReviewYaml { .. }
                    | Command::AcceptYamlCurrent { .. }
                    | Command::BackToYaml { .. }
                    | Command::CancelYaml { .. }
                    | Command::ApplyYaml { .. }
            );
        let workload = cfg!(feature = "workload-actions")
            && matches!(
                request,
                Command::ReadDeploymentScale { .. }
                    | Command::CheckDeploymentScale { .. }
                    | Command::CheckDeploymentDelete { .. }
                    | Command::CheckDeploymentRestart { .. }
                    | Command::ScaleDeployment { .. }
                    | Command::DeleteDeployment { .. }
                    | Command::RestartDeployment { .. }
                    | Command::ReadStatefulSetScale { .. }
                    | Command::CheckStatefulSetScale { .. }
                    | Command::CheckStatefulSetDelete { .. }
                    | Command::CheckStatefulSetRestart { .. }
                    | Command::ScaleStatefulSet { .. }
                    | Command::DeleteStatefulSet { .. }
                    | Command::RestartStatefulSet { .. }
            );
        let shell = cfg!(feature = "pod-shells")
            && matches!(
                request,
                Command::ShellInput { .. }
                    | Command::ShellResize { .. }
                    | Command::ShellClose { .. }
            );
        let files = cfg!(feature = "pod-files") && matches!(request, Command::FileAccess { .. });
        let forward = cfg!(feature = "port-forwards")
            && matches!(
                request,
                Command::StartForward { .. }
                    | Command::ListForwards { .. }
                    | Command::StopForward { .. }
            );
        let volume = cfg!(feature = "volume-browser")
            && matches!(
                request,
                Command::InspectVolume { .. }
                    | Command::InspectReleasedVolume { .. }
                    | Command::CreateVolumePriority { .. }
                    | Command::StartVolume { .. }
                    | Command::ClaimVolume { .. }
                    | Command::EndVolume { .. }
                    | Command::ExtendVolume { .. }
            );
        if !volume
            && !files
            && !forward
            && !editing
            && !shell
            && !workload
            && !matches!(
                request,
                Command::Capabilities
                    | Command::Sources
                    | Command::OidcInfo { .. }
                    | Command::LocalChoices
                    | Command::SaveConnection { .. }
                    | Command::EditConnection { .. }
                    | Command::RemoveConnection { .. }
                    | Command::ActivateAdc { .. }
                    | Command::SignInStart
                    | Command::SignInStatus { .. }
                    | Command::SignInCancel { .. }
                    | Command::Forget { .. }
                    | Command::OidcSet { .. }
                    | Command::OidcBegin { .. }
                    | Command::OidcStatus { .. }
                    | Command::OidcCancel { .. }
                    | Command::OidcRetrySave { .. }
                    | Command::Projects { .. }
                    | Command::Clusters { .. }
                    | Command::Connect { .. }
                    | Command::Kinds { .. }
                    | Command::RevealSecret { .. }
                    | Command::Details { .. }
                    | Command::Events { .. }
                    | Command::Disconnect { .. }
            )
        {
            return Err(String::new());
        }
        let session = self.0.clone();
        let worker = self
            .1
            .spawn(async move { session.engine.call(session.owner, request).await });
        // A dropped GUI read should not leave a large abandoned response on the worker.
        struct Cancel(tokio::task::AbortHandle);
        impl Drop for Cancel {
            fn drop(&mut self) {
                self.0.abort()
            }
        }
        let _cancel = Cancel(worker.abort_handle());
        worker.await.map_err(|_| String::new())?.map_err(|e| {
            #[cfg(feature = "yaml-edits")]
            if let Some(reviewing) = validation {
                return gpui_pods::yaml_edit::edit_error(&e.code, &e.message, reviewing);
            }
            e.code
        })
    }
    pub async fn call(&self, command: Value) -> Result<Value, ()> {
        serde_json::to_value(self.invoke(command).await.map_err(|_| ())?).map_err(|_| ())
    }
    pub fn protect_draft(_: bool) {}
    pub async fn operation(&self, command: Value) -> Result<Value, String> {
        serde_json::to_value(self.invoke(command).await?).map_err(|_| String::new())
    }
    pub async fn details_missing(&self, command: Value) -> bool {
        command["type"] == "details"
            && matches!(self.invoke(command).await,Err(code) if code=="notFound")
    }
    pub fn stream(&self, request: Value) -> Result<Stream, ()> {
        self.subscribe(request, None, Projection::Table)
    }
    pub fn view(&self, request: Value, kind: Kind, scope: Vec<String>) -> Result<Stream, ()> {
        self.project(request, kind, scope, Projection::Table)
    }
    pub fn project(
        &self,
        request: Value,
        kind: Kind,
        scope: Vec<String>,
        mode: Projection,
    ) -> Result<Stream, ()> {
        self.subscribe(request, Some((kind, scope)), mode)
    }
    fn subscribe(
        &self,
        request: Value,
        view: Option<(Kind, Vec<String>)>,
        mode: Projection,
    ) -> Result<Stream, ()> {
        let sub: Subscription = serde_json::from_value(request).map_err(|_| ())?;
        if !(cfg!(feature = "volume-browser")
            && matches!(
                sub,
                Subscription::VolumeRead { .. } | Subscription::VolumeStatus { .. }
            ))
            && !(cfg!(feature = "pod-files") && matches!(sub, Subscription::PodFiles { .. }))
            && !matches!(
                sub,
                Subscription::View { .. }
                    | Subscription::Namespaces { .. }
                    | Subscription::PodLogs { .. }
                    | Subscription::ClusterInfo { .. }
                    | Subscription::FluxGraph { .. }
                    | Subscription::Flux { .. }
                    | Subscription::Routes { .. }
                    | Subscription::Workloads { .. }
                    | Subscription::PodUsage { .. }
                    | Subscription::PodMetrics { .. }
                    | Subscription::ClusterHistory { .. }
                    | Subscription::PodHistory { .. }
            )
        {
            return Err(());
        }
        let (tx, rx) = async_channel::bounded(2);
        let session = self.0.clone();
        let worker = self.1.spawn(async move {
            let failure = |e: kubecmdr_core::AppError| {
                Err(FeedFailure {
                    code: e.code,
                    retryable: e.retryable,
                })
            };
            let mut pages = Pages::new(mode);
            let result = if view.is_some() {
                session.engine.subscribe_pages(session.owner, sub).await
            } else {
                session.engine.subscribe(session.owner, sub).await
            };
            let mut feed = match result {
                Ok(feed) => feed,
                Err(e) => {
                    let _ = tx.send(failure(e)).await;
                    return;
                }
            };
            while let Some(result) = feed.recv().await {
                let frame = match result {
                    Ok(frame) => frame,
                    Err(e) => {
                        let _ = tx.send(failure(e)).await;
                        return;
                    }
                };
                let payload = match frame.payload {
                    kubecmdr_core::Payload::SnapshotPage {
                        offset,
                        total,
                        objects,
                    } => {
                        let Ok(objects) = serde_json::from_str(objects.as_ref().get()) else {
                            return;
                        };
                        Payload::SnapshotPage {
                            offset,
                            total,
                            objects,
                        }
                    }
                    kubecmdr_core::Payload::Change { change } => Payload::Change { change },
                    kubecmdr_core::Payload::Status { message } => Payload::Status { message },
                    kubecmdr_core::Payload::Log { chunk } => Payload::Log { chunk },
                    kubecmdr_core::Payload::ClusterInfo {
                        nodes,
                        nodes_error,
                        metrics_error,
                    } => Payload::ClusterInfo {
                        nodes,
                        nodes_error,
                        metrics_error,
                    },
                    kubecmdr_core::Payload::FluxGraph { snapshot } => Payload::FluxGraph {
                        snapshot: snapshot.into(),
                    },
                    kubecmdr_core::Payload::Flux { snapshot } => Payload::Flux {
                        snapshot: snapshot.into(),
                    },
                    kubecmdr_core::Payload::Routes { snapshot } => Payload::Routes { snapshot },
                    kubecmdr_core::Payload::Workloads {
                        allocations,
                        charts,
                    } => Payload::Workloads {
                        allocations,
                        charts: charts
                            .into_iter()
                            .map(|c| gpui_pods::cluster_info::Chart {
                                kind: c.kind,
                                resource: c.resource.map(|r| r.to_string()),
                                counts: c.counts,
                                error: c.error,
                            })
                            .collect(),
                    },
                    kubecmdr_core::Payload::PodUsage { samples } => Payload::PodUsage { samples },
                    kubecmdr_core::Payload::PodMetrics {
                        timestamp,
                        containers,
                        partial,
                    } => Payload::PodMetrics(gpui_pods::pod_metrics::Reading {
                        timestamp,
                        containers,
                        partial,
                    }),
                    kubecmdr_core::Payload::MetricHistory {
                        end,
                        points,
                        partial,
                    } => Payload::MetricHistory(gpui_pods::trends::CloudHistory {
                        end,
                        points,
                        partial,
                    }),
                    #[cfg(feature = "pod-files")]
                    kubecmdr_core::Payload::PodFiles { result } => Payload::PodFiles {
                        result: serde_json::to_value(result).unwrap_or_default(),
                    },
                    #[cfg(feature = "volume-browser")]
                    kubecmdr_core::Payload::VolumeStatus { status } => {
                        let Ok(status) = serde_json::from_value(
                            serde_json::to_value(status).unwrap_or_default(),
                        ) else {
                            break;
                        };
                        Payload::VolumeStatus { status }
                    }
                    #[cfg(feature = "volume-browser")]
                    kubecmdr_core::Payload::VolumeRead { result } => Payload::VolumeRead {
                        result: serde_json::to_value(result).unwrap_or_default(),
                    },
                    kubecmdr_core::Payload::End => Payload::End,
                    _ => break,
                };
                let packet = Packet {
                    generation: frame.generation,
                    sequence: frame.sequence,
                    payload,
                };
                let result = match pages.accept(packet, view.as_ref()) {
                    Ok(Some(packet)) => Ok(packet),
                    Ok(None) => {
                        tokio::task::yield_now().await;
                        continue;
                    }
                    Err(error) => {
                        let _ = tx.send(Err(error)).await;
                        return;
                    }
                };
                if tx.send(result).await.is_err() {
                    break;
                }
            }
        });
        Ok(Stream { rx, worker })
    }
}

#[test]
fn isolated_desktop_profile_and_read_boundary() {
    use serde_json::json;
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".kube")).unwrap();
    std::fs::write(
        home.path().join(".kube/config"),
        include_str!("../../../../fixtures/local/mixed.yaml"),
    )
    .unwrap();
    let host = Host::at(home.path()).unwrap();
    host.1.block_on(async {
        let result = host.call(json!({"type":"sources"})).await.unwrap();
        assert_eq!(result["sources"][0]["contexts"][0]["name"], "test");
        assert!(!result.to_string().contains("fake-only"));
        let selection = first_context(&result);
        assert!(matches!(
            serde_json::from_value(selection),
            Ok(Command::Connect { .. })
        ));
        assert!(host.call(json!({"type":"logout"})).await.is_err());
        let capabilities = host.call(json!({"type":"capabilities"})).await.unwrap();
        assert_eq!(capabilities["yamlEdits"], cfg!(feature="yaml-edits"));
        assert_eq!(capabilities["portForwarding"], cfg!(feature="port-forwards"));
        let cmd=json!({"type":"cancelYaml","edit": kubecmdr_core::EditId::new()});
        assert_eq!(host.operation(cmd).await.unwrap_err(),if cfg!(feature="yaml-edits"){"editExpired"}else{""});
        assert_eq!(
            host.call(json!({"type":"sources"})).await.unwrap()["type"],
            "sources"
        );
        let view = kubecmdr_core::View {
            connection: kubecmdr_core::ConnectionId::new(),
            resource: kubecmdr_core::ResourceId::new(),
            namespace: None,
            generation: 1,
        };
        let shell=json!({"type":"podShell","object":{"view":view,"name":"api","namespace":"default","uid":"sample"},"container":"app"});
        assert!(matches!(serde_json::from_value(shell.clone()), Ok(Subscription::PodShell{..})));
        assert!(host.stream(shell).is_err());
        for (command, enabled) in [
            (json!({"type":"fileAccess","connection":view.connection,"enable":false}),cfg!(feature="pod-files")),
            (json!({"type":"listForwards","connection":view.connection}),cfg!(feature="port-forwards")),
        ] {
            let response = host.operation(command).await;
            assert_eq!(response.is_ok() || response.unwrap_err()!="",enabled);
        }
        let request=json!({"type":"podFiles","object":{"view":view,"name":"api","namespace":"default","uid":"sample"},"container":"app","action":"list","path":"/"});
        assert_eq!(host.stream(request).is_ok(),cfg!(feature="pod-files"));
        let volume=json!({"type":"volumeStatus","handle":"test"});
        assert_eq!(host.stream(volume).is_ok(),cfg!(feature="volume-browser"));
        let close = json!({"type":"shellClose","connection":view.connection,"shell":kubecmdr_core::SubscriptionId::new()});
        let err = host.operation(close).await.unwrap_err();
        assert_eq!(!err.is_empty(),cfg!(feature="pod-shells"));
    })
}

#[cfg(test)]
#[allow(dead_code)]
mod fixture_api {
    include!("../../../../crates/cluster/tests/support/yaml.rs");
}

#[test]
fn desktop_profile_discovers_lists_and_watches_pods() {
    use gpui_pods::{
        inventory::Inventory,
        live_protocol::{Health, Watch, subscription},
        resources,
    };
    use serde_json::json;
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".kube");
    std::fs::create_dir(&dir).unwrap();
    // Keep the fixture server alive on its own runtime, like a remote API.
    let server = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let api = server.block_on(fixture_api::Server::start(|r| {
        let pod = |phase: &str, rv: &str| {
            json!({
               "metadata":{"name":"api","namespace":"default","uid":"sample","resourceVersion":rv},
               "spec":{"containers":[{"name":"app"}]},
               "status":{"phase":phase,"containerStatuses":[{"name":"app","state":{"running":{}}}]}
            })
        };
        let body = match r.path.split('?').next()? {
            "/api/v1" => json!({"resources":[
              {"name":"nodes","namespaced":false,"kind":"Node","verbs":["list","watch"]},
              {"name":"secrets","namespaced":true,"kind":"Secret","verbs":["list","get"]},
              {"name":"pods","namespaced":true,"kind":"Pod","verbs":["list","watch","get","patch"]}
            ]}),
            "/api/v1/namespaces/default/secrets/synthetic" => json!({
                "apiVersion":"v1","kind":"Secret",
                "metadata":{"name":"synthetic","namespace":"default","uid":"example","resourceVersion":"42"},
                "data":{"sample":"Zml4dHVyZQ==","binary":"/w=="}
            }),
            "/apis/kustomize.toolkit.fluxcd.io/v1"=>json!({"resources":[{"name":"kustomizations","namespaced":true,"kind":"Kustomization","verbs":["list"]}]}),
            "/apis/kustomize.toolkit.fluxcd.io/v1/kustomizations"=>json!({"metadata":{"resourceVersion":"1"},"items":[{"metadata":{"uid":"site-id","name":"site","namespace":"default"}}]}),
            "/apis/kustomize.toolkit.fluxcd.io/v1/namespaces/default/kustomizations/site"=>json!({"metadata":{"uid":"site-id","name":"site","namespace":"default"},"status":{"inventory":{"entries":[{"id":"default_api__Pod"}]}}}),
            "/apis/apps/v1"=>json!({"resources":[{"name":"deployments","namespaced":true,"kind":"Deployment","verbs":["list","watch"]}]}),
            "/apis/authorization.k8s.io/v1/selfsubjectaccessreviews"=>json!({"status":{"allowed":r.body["spec"]["resourceAttributes"]["verb"]!="delete"}}),
            "/apis/apps/v1/namespaces/default/deployments/web/scale" if r.method=="PUT"=>r.body.clone(),
            "/apis/apps/v1/namespaces/default/deployments/web/scale"=>json!({"apiVersion":"autoscaling/v1","kind":"Scale","metadata":{"uid":"deploy","name":"web","namespace":"default","resourceVersion":"42"},"spec":{"replicas":3}}),
            "/apis" => json!({"groups":[{"name":"apps","preferredVersion":{"version":"v1"}},{"name":"kustomize.toolkit.fluxcd.io","preferredVersion":{"version":"v1"}},{"name":"metrics.k8s.io","preferredVersion":{"version":"v1beta1"}},{"name":"networking.k8s.io","preferredVersion":{"version":"v1"}}]}),
            "/apis/networking.k8s.io/v1"=>json!({"resources":[{"name":"ingresses","namespaced":true,"kind":"Ingress","verbs":["list","watch"]}]}),
            "/apis/networking.k8s.io/v1/namespaces/default/ingresses"=>json!({
                "metadata":{"resourceVersion":"1"},
                "items":[{"kind":"Ingress","apiVersion":"networking.k8s.io/v1","metadata":{"name":"portal","namespace":"default","uid":"portal"},
                "spec":{"rules":[{"host":"web.example.test","http":{"paths":[{"path":"/orders","pathType":"Prefix","backend":{"service":{"name":"api","port":{"number":80}}}}]}}]}}]
            }),
            "/apis/metrics.k8s.io/v1beta1"=>json!({"resources":[{"name":"nodes","kind":"NodeMetrics","namespaced":false,"verbs":["list"]},{"name":"pods","kind":"PodMetrics","namespaced":true,"verbs":["list","get"]}]}),
            "/api/v1/nodes"=>json!({"items":[{"metadata":{"name":"worker"},"status":{"allocatable":{"cpu":"4","memory":"8Gi"}}}]}),
            "/apis/metrics.k8s.io/v1beta1/nodes"=>json!({"items":[{"metadata":{"name":"worker"},"timestamp":"2026-01-01T00:00:10Z","usage":{"cpu":"125m","memory":"1Gi"}}]}),
            "/api/v1/pods"=>json!({"items":[{"metadata":{"name":"example","namespace":"default","uid":"example"},"spec":{"nodeName":"worker","containers":[{"name":"main","resources":{"requests":{"cpu":"500m"}}}]}}]}),
            "/apis/metrics.k8s.io/v1beta1/namespaces/default/pods" =>json!({"items":[{"metadata":{"namespace":"default","name":"api","uid":"sample"},"timestamp":"2026-01-01T00:00:10Z","containers":[{"name":"app","usage":{"cpu":"25m","memory":"64Mi"}}]}]}),
            "/apis/metrics.k8s.io/v1beta1/namespaces/default/pods/api"=>json!({"metadata":{"name":"api","namespace":"default","uid":"sample"},"timestamp":"2026-01-01T00:00:10Z","containers":[{"name":"app","usage":{"cpu":"25m","memory":"64Mi"}}]}),
            "/api/v1/namespaces/default/pods/api" => {
                let mut value = pod("Running", "2");
                value["apiVersion"] = "v1".into();
                value["kind"] = "Pod".into();
                let key = "kubecmdr.io/last-edited-at";
                value["metadata"]["annotations"][key] = json!("2026-01-01T00:00:00Z");
                if r.method=="PATCH" {
                    value["metadata"]["labels"]=json!({"app":"demo"});
                    // Echo only the time actually sent in this dry run or live patch.
                    if let Some(stamp) = r.body.as_array()?.iter().find(|op| {
                        op["op"] == "add" && op["path"] == "/metadata/annotations"
                    }) {
                        value["metadata"]["annotations"] = stamp["value"].clone();
                    }
                }
                value
            }
            "/api/v1/namespaces/default/pods/api/log" => return Some((200, "hello 🌱\n".into())),
            "/api/v1/namespaces/default/events" => json!({"items":[
                {"involvedObject":{"uid":"sample"},"reason":"Started"},
                {"involvedObject":{"uid":"another"},"reason":"Ignored"}
            ]}),
            "/api/v1/namespaces/default/pods" if r.path.contains("watch=") => {
                let event = json!({"type":"MODIFIED","object":pod("Running","2")});
                return Some((200, format!("{event}\n")));
            }
            "/api/v1/namespaces/default/pods" => json!({
                "metadata":{"resourceVersion":"1"},"items":[pod("Pending","1")]
            }),
            _ => return Some((404, "{}".into())),
        };
        Some((200, body.to_string()))
    }));
    std::fs::write(dir.join("ca.pem"), &api.ca).unwrap();
    let config = include_str!("../../../../fixtures/local/mixed.yaml")
        // Match the key alone so CRLF checkouts also get the second context.
        .replace(
            "clusters:",
            "- name: stage\n  context: {cluster: fixture, user: synthetic}\nclusters:",
        )
        .replace("    exec: {command: never-run}", "")
        .replace(
            "https://fixture.invalid",
            &format!("{}, certificate-authority: ca.pem", api.endpoint),
        );
    std::fs::write(dir.join("config"), config).unwrap();
    let host = Host::at(home.path()).unwrap();
    host.1.block_on(async {
        let sources = host.call(json!({"type":"sources"})).await.unwrap();
        let reply = host
            .call(first_context(&sources))
            .await
            .unwrap();
        let id = reply["connection"].as_str().unwrap();
        let selected = first_context(&sources)["selection"].clone();
        let mut next = selected.clone();
        next["context"] = json!(if selected["context"]=="test" { "stage" } else { "test" });
        assert!(host.call(json!({"type":"saveConnection","selection":next,"label":"wrong"})).await.is_err());
        assert_eq!(host.call(json!({"type":"saveConnection","selection":selected,"label":"Team"})).await.unwrap()["type"],"saved");
        let choices = host.call(json!({"type":"localChoices"})).await.unwrap();
        assert_eq!(choices["saved"][0]["selection"],selected);
        assert_eq!(host.call(json!({"type":"editConnection","selection":selected,"context":next["context"],"label":"Stage"})).await.unwrap()["type"],"saved");
        let choices = host.call(json!({"type":"localChoices"})).await.unwrap();
        assert_eq!(choices["saved"][0]["selection"],next);
        assert_eq!(host.call(json!({"type":"removeConnection","selection":next})).await.unwrap()["type"],"removed");
        assert_eq!(host.call(json!({"type":"localChoices"})).await.unwrap()["saved"],json!([]));
        assert!(dir.join("config").is_file());
        #[cfg(feature="pod-files")]
        for (enable,expected) in [(false,false),(true,true),(false,true)]{
            let value=host.operation(json!({"type":"fileAccess","connection":id,"enable":enable})).await.unwrap();
            assert_eq!(value,json!({"type":"fileAccess","allowed":true,"enabled":expected}));
        }
        #[cfg(feature="port-forwards")]
        {
            let capabilities=host.call(json!({"type":"capabilities"})).await.unwrap();
            let state=host.operation(json!({"type":"listForwards","connection":id})).await;
            assert_eq!(capabilities["portForwarding"],true);
            assert!(gpui_pods::forwarding::Snapshot::parse(state.unwrap()).unwrap().items.is_empty());
        }
        let mut reply = host
            .call(json!({"type":"kinds","connection":id}))
            .await
            .unwrap();
        let mut catalog=resources::discover(serde_json::from_value(reply["kinds"].take()).unwrap());
        {
            let kind = catalog.iter().find(|k| k.secret()).unwrap();
            let view = subscription(id, kind, &["default".into()], 1)["view"].take();
            let mut request = json!({"type":"revealSecret","key":"sample","resourceVersion":"42",
                "object":{"view":view,"name":"synthetic","namespace":"default","uid":"example"}});
            let value = host.call(request.clone()).await.unwrap();
            assert!(value == json!({"type":"secretValue","encoding":"utf8","value":"fixture"}));
            request["key"] = json!("binary");
            let value = host.call(request.clone()).await.unwrap();
            assert!(value == json!({"type":"secretValue","encoding":"base64","value":"/w=="}));
            request["resourceVersion"] = json!("41");
            assert!(host.call(request).await.is_err());
        }
        {
            use gpui_pods::workload_actions::{Action::*,Session,Stage,Access};
            let k=catalog.iter().find(|k|k.kind=="Deployment").unwrap();
            let view=subscription(id,k,&["default".into()],1)["view"].take();
            let mut action=Session::new(k,json!({"view":view,"name":"web","namespace":"default","uid":"deploy"})).unwrap();
            if cfg!(feature="workload-actions"){
                for a in [Scale,Delete,Restart]{
                    action.checked(a,host.operation(action.check(a)).await.unwrap());
                }
                assert_eq!(action.access(Delete),Access::Denied);
                assert_eq!(action.access(Restart),Access::Allowed);
                let read=action.choose(Scale).unwrap();
                action.read_scale(host.operation(read).await.unwrap());
                assert_eq!(action.current(),Some(3));
                let cmd=action.submit("2").unwrap();
                action.finish(host.operation(cmd).await.unwrap());
                assert_eq!(action.stage,Stage::Done(Scale));
                let trace=api.trace.lock().unwrap();
                let writes=trace.iter().filter(|r|r.method=="PUT").collect::<Vec<_>>();
                assert_eq!(writes.len(),1);
                assert_eq!(writes[0].body["metadata"]["resourceVersion"],"42");
                assert_eq!(writes[0].body["metadata"]["uid"],"deploy");
                assert_eq!(writes[0].body["spec"]["replicas"],2);
            }else{
                assert!(host.operation(action.check(Scale)).await.is_err());
                let mut cmd=action.check(Delete);
                cmd["type"]=json!("deleteDeployment");
                assert!(host.operation(cmd).await.is_err());
            }
        }
        let mut tree=gpui_pods::inventory::flux::Tree::default();
        tree.refresh();
        for parent in [None, Some("site-id")]{
            let command=tree.request(id,parent,&catalog).unwrap();
            let mut flux=host.stream(command).unwrap();
            let reply=flux.next().await.unwrap();
            assert_eq!((reply.sequence,reply.generation),(1,1));
            let Payload::Flux{snapshot}=reply.payload else{panic!("Expected Flux inventory");};
            if parent.is_none(){
                // The orphan Kustomization deliberately has no sourceRef.
                assert_eq!(snapshot.issues.len(),1);
                assert_eq!(snapshot.issues[0].reason,"unresolved");
            }else{assert!(snapshot.issues.is_empty());}
            let end=flux.next().await.unwrap();
            assert!(matches!(end.payload,Payload::End));
            assert!(tree.finish(1,parent,Some(snapshot)));
            if parent.is_none(){assert!(tree.toggle("site-id"));}
        }
        let pod=tree.node("sample").unwrap().inspector(1,&catalog).unwrap();
        assert_eq!(pod.entry(pod.selected().unwrap()).row.name,"api");
        let root=tree.node("site-id").unwrap();
        assert!(root.graph_root(&catalog));
        let mut graph=host.stream(json!({"type":"fluxGraph","object":root.object(id,4)})).unwrap();
        let reply=graph.next().await.unwrap();
        assert_eq!((reply.sequence,reply.generation),(1,4));
        let Payload::FluxGraph{snapshot}=reply.payload else{panic!("Expected Flux graph");};
        assert!(snapshot.matches(root));
        let projected=gpui_pods::inventory::flux::graph::Graph::new(&snapshot,&Default::default(),&catalog);
        assert!(projected.get("sample").is_some());
        assert!(matches!(graph.next().await.unwrap().payload,Payload::End));
        let mut routes=host.stream(json!({"type":"routes","view":{"connection":id,"generation":3},"namespaces":["default"]})).unwrap();
        let reply=routes.next().await.unwrap();
        assert_eq!((reply.sequence,reply.generation),(1,3));
        let Payload::Routes{snapshot}=reply.payload else{panic!("Expected route inventory");};
        let end=routes.next().await.unwrap();
        assert!(matches!(end.payload,Payload::End));
        assert_eq!((end.sequence,end.generation),(2,3));
        let table=gpui_pods::inventory::related::route_table::Table::new(3,vec!["default".into()],snapshot);
        assert!(table.notices.is_empty());
        assert_eq!(table.group_count(),1);
        let row=table.row(0);
        assert_eq!(row.host,"web.example.test");
        assert_eq!(row.matcher.path,"/orders");
        assert_eq!(row.action(),"api:80");
        let source=table.inspector(row.id,&catalog).unwrap();
        assert_eq!(source.entry(source.selected().unwrap()).row.uid,"portal");
        let kind=catalog.remove(0);
        assert!(kind.pods());
        for command in ["clusterInfo", "workloads"] {
            let mut stream = host
                .stream(json!({"type":command,"view":{"connection":id,"generation":1}}))
                .unwrap();
            let packet = tokio::time::timeout(std::time::Duration::from_secs(5), stream.next())
                .await
                .unwrap()
                .unwrap();
            match packet.payload {
                Payload::ClusterInfo {
                    nodes,
                    nodes_error: None,
                    metrics_error: None,
                } if command == "clusterInfo" => {
                    assert_eq!(nodes[0].cpu, Some(0.125));
                    assert_eq!(nodes[0].allocatable_memory, Some(8.));
                }
                Payload::Workloads {
                    allocations: Some(data),
                    charts,
                } if command == "workloads" => {
                    assert_eq!(data["worker"].cpu.requested, Some(0.5));
                    let pod = charts.iter().find(|c| c.kind == "Pod").unwrap();
                    assert_eq!(pod.resource.as_ref(), Some(&kind.id));
                    assert_eq!(pod.total(), 1);
                }
                _ => panic!("expected a Node table summary for {command}"),
            }
        }
        let scope = vec!["default".to_owned()];
        let mut feed = host
            .view(
                subscription(id, &kind, &scope, 1),
                kind.clone(),
                scope.clone(),
            )
            .unwrap();
        let mut inv = Inventory::connected(1, kind, scope);
        let mut watch = Watch::new(1);
        for phase in ["Pending", "Pending", "Running"] {
            let frame = tokio::time::timeout(std::time::Duration::from_secs(5), feed.next())
                .await
                .unwrap()
                .unwrap();
            if !inv.has_snapshot() {
                assert!(matches!(frame.payload, Payload::Projected(_)));
            }
            assert!(watch.accept(frame, &mut inv));
            assert_eq!(inv.entry(inv.visible[0]).row.status, phase);
        }
        assert_eq!(watch.health, Health::Live);
        drop(feed);
        let request =
            gpui_pods::inventory::usage::requests(id, inv.kind.as_ref().unwrap(), inv.scope(), 1)
                .remove(0);
        let mut usage = host.stream(request).unwrap();
        let packet = tokio::time::timeout(std::time::Duration::from_secs(5), usage.next())
            .await
            .unwrap()
            .unwrap();
        let Payload::PodUsage { samples } = packet.payload else {
            panic!("expected a usage batch")
        };
        // The worker projects a second Pod subscription without any table rows.
        let mode = Projection::Members(gpui_pods::inventory::related::Target::Namespace);
        let pod = inv.kind.as_ref().unwrap().clone();
        let mut related = host
            .project(
                subscription(id, &pod, inv.scope(), 2),
                pod.clone(),
                inv.scope().to_vec(),
                mode,
            )
            .unwrap();
        let mut members = Inventory::projected(2, pod, inv.scope().to_vec(), mode);
        let mut watch = Watch::new(2);
        for expected in [0, 0, 1] {
            let frame = tokio::time::timeout(std::time::Duration::from_secs(5), related.next())
                .await
                .unwrap()
                .unwrap();
            assert!(watch.accept(frame, &mut members));
            assert!(members.visible.is_empty());
            assert_eq!(members.related_count(), expected);
        }
        drop(related);
        assert!(inv.update_usage(packet.generation, Some("default"), samples, 1767225610000));
        assert_eq!(inv.entry(inv.visible[0]).cpu, Some(25.));
        assert_eq!(inv.entry(inv.visible[0]).memory, Some(64.));
        use gpui_pods::inspection::{Inspection, Read};
        inv.select(inv.visible[0]);
        let mut panel = Inspection::selected(&inv, id, 1).unwrap();
        for read in [Read::Details, Read::Events] {
            let reply = host.call(panel.command(read)).await.unwrap();
            panel.finish(read, Some(reply));
        }
        #[cfg(feature="yaml-edits")]
        {
            use gpui_pods::yaml_edit::{Action,Effect,Session};
            let mut session=Session::default();
            let mut request=panel.command(Read::Details);
            request["type"]=json!("beginYaml");
            let Effect::Draft(yaml)=session.finish(Ok(host.operation(request).await.unwrap()),0) else {panic!("expected a draft")};
            let key = "kubecmdr.io/last-edited-at";
            assert!(!yaml.contains(key));
            assert!(!session.baseline.contains(key));
            let invalid=session.request(Action::Review,"kind: Pod\nkind: Pod\n",1).unwrap();
            let Effect::Invalid(error)=session.finish(host.operation(invalid).await,1) else {panic!("expected a duplicate key")};
            assert_eq!(error.to_string(),"Duplicate mapping key (line 2, column 1).");
            let reserved = yaml.replace("metadata:", &format!("metadata:\n  annotations:\n    {key}: manual"));
            let invalid = session.request(Action::Review, &reserved, 1).unwrap();
            let Effect::Invalid(error) = session.finish(host.operation(invalid).await, 1) else {
                panic!("expected a protected annotation diagnostic")
            };
            assert_eq!(error.to_string(), "Remove kubecmdr.io/last-edited-at from the draft. kubecmdr sets it on Apply.");
            assert!(!api.trace.lock().unwrap().iter().any(|r| r.method=="PATCH"));
            let draft=yaml.replace("metadata:", "metadata:\n  labels:\n    app: demo");
            let review=session.request(Action::Review,&draft,1).unwrap();
            session.finish(Ok(host.operation(review).await.unwrap()),2);
            let patches=||api.trace.lock().unwrap().iter().filter(|r| r.method=="PATCH").map(|r|r.path.contains("dryRun=All")).collect::<Vec<_>>();
            assert_eq!(patches(),vec![true]);
            let rows = &session.preview.as_ref().unwrap().rows;
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].path, "/metadata/labels");
            let apply=session.request(Action::Apply,&draft,3).unwrap();
            let Effect::Finished(result)=session.finish(Ok(host.operation(apply).await.unwrap()),4) else {panic!("expected an applied patch")};
            assert_eq!(result["written"],true);
            assert_eq!(result["object"]["metadata"]["labels"]["app"],"demo");
            assert_eq!(result["object"]["metadata"]["annotations"][key], "2026-12-19T14:32:08Z");
            assert!(result["yaml"].as_str().unwrap().contains(key));
            assert_eq!(result["adjusted"], false);
            assert_eq!(patches(),vec![true,false]);
        }
        // A non-GKE fixture has no monitoring source. Preserve the engine retry
        // flag through the native adapter without exposing an error body.
        for command in [
            panel.history().unwrap(),
            json!({"type":"clusterHistory","view":{"connection":id,"generation":1}}),
        ] {
            let mut history = host.stream(command).unwrap();
            let failure =
                tokio::time::timeout(std::time::Duration::from_secs(5), history.next_result())
                    .await
                    .unwrap()
                    .err()
                    .unwrap();
            assert_eq!(failure.code, "unavailable");
            assert!(!failure.retryable);
        }
        let mut metrics = host.stream(panel.metrics().unwrap()).unwrap();
        let frame = tokio::time::timeout(std::time::Duration::from_secs(5), metrics.next())
            .await
            .unwrap()
            .unwrap();
        let Payload::PodMetrics(reading) = frame.payload else {
            panic!("expected selected metrics")
        };
        let mut summary = gpui_pods::pod_metrics::Metrics::default();
        summary.finish(Some(reading), 1767225610000);
        assert_eq!(summary.trend.latest().values, [Some(25.), Some(64.)]);
        let mut logs = host
            .stream(panel.logs("app", false, true).unwrap())
            .unwrap();
        let mut text = String::new();
        loop {
            let frame = tokio::time::timeout(std::time::Duration::from_secs(5), logs.next())
                .await
                .unwrap()
                .unwrap();
            match frame.payload {
                Payload::Log { chunk } => text.push_str(&chunk),
                Payload::End => break,
                _ => panic!("expected a log frame or end"),
            }
        }
        assert_eq!(text, "hello 🌱\n");
        assert!(
            api.trace
                .lock()
                .unwrap()
                .iter()
                .any(|r| r.path.contains("/pods/api/log?")
                    && r.path.contains("container=app")
                    && r.path.contains("tailLines=200")
                    && r.path.contains("previous=true"))
        );
        assert!(panel.details.value.unwrap().yaml().contains("Running"));
        let events = panel.events.value.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].reason, "Started");
        host.call(json!({"type":"disconnect","connection":id}))
            .await
            .unwrap();
        assert!(api.trace.lock().unwrap().iter().all(|r| r.method == "GET" ||
            (cfg!(feature="workload-actions") && (
                (r.method=="POST" && r.path=="/apis/authorization.k8s.io/v1/selfsubjectaccessreviews")
                || (r.method=="PUT" && r.path=="/apis/apps/v1/namespaces/default/deployments/web/scale")
            )) || (cfg!(feature="yaml-edits") && r.method=="PATCH" && r.path.starts_with("/api/v1/namespaces/default/pods/api?"))));
    });
}
#[cfg(feature = "pod-shells")]
pub struct ShellStream(kubecmdr_core::Feed);
#[cfg(feature = "pod-shells")]
impl ShellStream {
    pub async fn read(&mut self) -> Result<Value, String> {
        let frame = self
            .0
            .recv()
            .await
            .ok_or_else(String::new)?
            .map_err(|e| e.code)?;
        serde_json::to_value(frame).map_err(|_| String::new())
    }
}
#[cfg(feature = "pod-shells")]
impl Host {
    pub fn shells(&self) -> bool {
        true
    }
    pub async fn open_shell(&self, cmd: Value) -> Result<ShellStream, String> {
        let sub = serde_json::from_value(cmd).map_err(|_| String::new())?;
        if !matches!(sub, Subscription::PodShell { .. }) {
            return Err(String::new());
        }
        let session = self.0.clone();
        self.1
            .spawn(async move { session.engine.subscribe(session.owner, sub).await })
            .await
            .map_err(|_| String::new())?
            .map(ShellStream)
            .map_err(|e| e.code)
    }
}

#[cfg(all(test, feature = "pod-shells"))]
#[allow(dead_code)]
mod shell_tty {
    include!("../../../../fixtures/cluster/shell_tty.rs");
}

#[cfg(all(test, feature = "pod-shells"))]
#[test]
fn desktop_pty_round_trip() {
    use gpui_pods::{
        live_protocol::subscription,
        terminal::{Phase, Terminal},
    };
    use serde_json::json;
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".kube");
    std::fs::create_dir(&dir).unwrap();
    let server = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let mut api = server.block_on(shell_tty::start(vec![
        shell_tty::Tty::Echo,
        shell_tty::Tty::Echo,
    ]));
    std::fs::write(dir.join("ca.pem"), &api.cert).unwrap();
    let config = include_str!("../../../../fixtures/local/mixed.yaml")
        .replace("    exec: {command: never-run}", "")
        .replace(
            "https://fixture.invalid",
            &format!("{}, certificate-authority: ca.pem", api.endpoint),
        );
    std::fs::write(dir.join("config"), config).unwrap();
    let host = Host::at(home.path()).unwrap();
    let round_trip = async {
        let sources = host.call(json!({"type":"sources"})).await.unwrap();
        let reply = host.call(first_context(&sources)).await.unwrap();
        let id = reply["connection"].as_str().unwrap();
        let mut catalog = host
            .call(json!({"type":"kinds","connection":id}))
            .await
            .unwrap();
        let kinds: Vec<Kind> = serde_json::from_value(catalog["kinds"].take()).unwrap();
        let kind = kinds.iter().find(|k| k.pods()).unwrap();
        let view = subscription(id, kind, &["prod".into()], 7)["view"].take();
        let cmd = json!({
            "type":"podShell",
            "object":{"view":view,"name":"api","namespace":"prod","uid":"old"},
            "container":"worker"
        });
        for close in [false, true] {
            let mut stream = host.open_shell(cmd.clone()).await.unwrap();
            let mut t = Terminal::new(id.into(), 7);
            t.accept(stream.read().await.unwrap());
            assert_eq!(t.phase(), Phase::Active);
            if close {
                let reply = host.operation(t.close().unwrap()).await.unwrap();
                assert_eq!(reply["type"], "shellAck");
            } else {
                t.resize(100, 33);
                let resize = t.next_control().unwrap();
                t.ack(host.operation(resize).await);
                let (_, resize) = api.received.recv().await.unwrap();
                assert_eq!(resize[0], 4);
                let size: Value = serde_json::from_slice(&resize[1..]).unwrap();
                assert_eq!(size, json!({"Width":100,"Height":33}));
                t.input(b"hello");
                let input = t.next_control().unwrap();
                t.ack(host.operation(input).await);
                t.accept(stream.read().await.unwrap());
                assert_eq!(t.screen().contents(), "hello");
                t.input(b"exit");
                let exit = t.next_control().unwrap();
                t.ack(host.operation(exit).await);
                while t.open() {
                    t.accept(stream.read().await.unwrap())
                }
                assert_eq!(t.phase(), Phase::Exited(Some(0)));
                assert_eq!(t.screen().contents(), "hello🌱");
            }
            api.closed.recv().await.unwrap();
        }
    };
    host.1.block_on(async {
        tokio::time::timeout(std::time::Duration::from_secs(12), round_trip)
            .await
            .unwrap()
    });
}

#[cfg(all(test, feature = "port-forwards"))]
// Shared fixture uses the main workspace's Rust edition.
#[rustfmt::skip]
#[path = "../../../../crates/cluster/tests/support/forward.rs"]
mod forward_api;

#[cfg(all(test, feature = "port-forwards"))]
#[test]
fn desktop_forward_round_trip() {
    use forward_api::Reply::{Echo, Http};
    use gpui_pods::{
        forwarding::{Scheme, Snapshot, Target},
        live_protocol::subscription,
    };
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".kube");
    std::fs::create_dir(&dir).unwrap();
    let server = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let (api, trace) = server.block_on(forward_api::server(|path| {
        match path{
        "/api/v1"=>Http(200,include_str!("../../../../fixtures/cluster/core.json").into()),
        "/apis"=>Http(200,r#"{"groups":[]}"#.into()),
        "/api/v1/namespaces/prod/pods/api"=>Http(200,json!({
            "apiVersion":"v1","kind":"Pod","metadata":{"name":"api","namespace":"prod","uid":"old"},
            "spec":{"containers":[{"ports":[{"containerPort":80}]}]},"status":{"phase":"Running"}
        }).to_string()),
        _ if path.contains("/portforward?")=>Echo,
        _=>Http(404,"{}".into()),
    }
    }));
    let kubecmdr_core::Trust::CaPem(ca) = &api.trust else {
        panic!()
    };
    std::fs::write(dir.join("ca.pem"), ca).unwrap();
    let config = include_str!("../../../../fixtures/local/mixed.yaml")
        .replace("    exec: {command: never-run}", "")
        .replace(
            "https://fixture.invalid",
            &format!("{}, certificate-authority: ca.pem", api.endpoint()),
        );
    std::fs::write(dir.join("config"), config).unwrap();
    let host = Host::at(home.path()).unwrap();
    let run = async {
        let sources = host.call(json!({"type":"sources"})).await.unwrap();
        let reply = host.call(first_context(&sources)).await.unwrap();
        let id = reply["connection"].as_str().unwrap();
        let mut reply = host
            .call(json!({"type":"kinds","connection":id}))
            .await
            .unwrap();
        let kinds: Vec<Kind> = serde_json::from_value(reply["kinds"].take()).unwrap();
        let k = kinds.iter().find(|k| k.pods()).unwrap();
        let view = subscription(id, k, &["prod".into()], 7)["view"].take();
        let target = Target {
            kind: "Pod".into(),
            remote: 80,
            target: None,
            object: json!({"view":view,"name":"api","namespace":"prod","uid":"old"}),
        };
        let capabilities = host.call(json!({"type":"capabilities"})).await.unwrap();
        let result = host
            .operation(target.start("", Scheme::Http).unwrap())
            .await;
        assert_eq!(capabilities["portForwarding"], true);
        let mut reply = result.unwrap();
        let f = serde_json::from_value(reply["forward"].take()).unwrap();
        assert!(target.matches(&f));
        let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", f.local))
            .await
            .unwrap();
        socket.write_all(b"echo").await.unwrap();
        let mut response = [0; 4];
        socket.read_exact(&mut response).await.unwrap();
        assert_eq!(&response, b"echo");
        assert_eq!(trace.received(), b"echo");
        let reply = host
            .operation(json!({"type":"stopForward","connection":id,"id":f.id}))
            .await
            .unwrap();
        assert!(Snapshot::parse(reply).unwrap().items.is_empty());
        assert_eq!(socket.read(&mut response).await.unwrap(), 0);
    };
    host.1.block_on(async {
        tokio::time::timeout(std::time::Duration::from_secs(12), run)
            .await
            .unwrap()
    });
}

#[cfg(test)]
fn first_context(result: &Value) -> Value {
    gpui_pods::live_protocol::connections::sources(result)
        .into_iter()
        .flat_map(|source| source.contexts)
        .next()
        .unwrap()
        .choice
        .command
}

#[derive(Clone, Copy)]
pub enum ProfileFile {
    Kubeconfig,
    Adc,
    OAuth,
}

impl Host {
    async fn profile<T: Send + 'static>(
        &self,
        f: impl FnOnce(&LocalHost) -> kubecmdr_core::KResult<T> + Send + 'static,
    ) -> Result<T, ()> {
        let local = self.0.local.clone();
        self.1
            .spawn_blocking(move || f(&local))
            .await
            .map_err(|_| ())?
            .map_err(|_| ())
    }

    pub async fn oauth_status(&self) -> Result<(bool, bool, bool), ()> {
        self.profile(LocalHost::oauth_status).await
    }

    pub async fn reset_oauth(&self) -> Result<(), ()> {
        self.profile(LocalHost::reset_oauth_client).await
    }

    pub async fn import_file(&self, file: ProfileFile, path: std::path::PathBuf) -> Result<(), ()> {
        self.profile(move |local| match file {
            ProfileFile::Kubeconfig => local.add_kubeconfig(path).map(|_| ()),
            ProfileFile::Adc => local.set_adc(path),
            ProfileFile::OAuth => local.set_oauth_client(path),
        })
        .await
    }

    pub async fn start_login(
        &self,
        cx: &mut gpui::AsyncApp,
        active: impl Fn() -> bool,
    ) -> Result<String, ()> {
        let reply = self
            .invoke(serde_json::json!({"type":"signInStart"}))
            .await
            .map_err(|_| ())?;
        let kubecmdr_core::Reply::SignInStart { attempt } = reply else {
            return Err(());
        };
        // Only a freshly issued Google attempt can open the system browser.
        if !active()
            || !attempt
                .url
                .starts_with("https://accounts.google.com/o/oauth2/v2/auth?")
        {
            let _ = self
                .call(serde_json::json!({"type":"signInCancel","attempt":attempt.id}))
                .await;
            return Err(());
        }
        cx.update(|app| app.open_url(&attempt.url));
        Ok(attempt.id.to_string())
    }
}

#[test]
fn desktop_profile_import_cancel_and_forget() {
    use kubecmdr_core::{AccountId, AccountRef, Endpoint, ProviderKind};
    use kubecmdr_local::{ConnectionReference, GoogleReference, References, SavedTarget};
    use serde_json::json;
    use std::fs;
    let home = tempfile::tempdir().unwrap();
    let adc = home.path().join("profile.json");
    let kube = home.path().join("trusted.yaml");
    let client = home.path().join("client.json");
    fs::write(&adc, b"{}").unwrap();
    fs::write(&kube, include_str!("../../../../fixtures/local/mixed.yaml")).unwrap();
    fs::write(
        &client,
        r#"{"installed":{"client_id":"test","client_secret":"fixture"}}"#,
    )
    .unwrap();
    let id = AccountId::new();
    Profile::Desktop
        .save(
            home.path(),
            &References {
                accounts: vec![GoogleReference {
                    account: AccountRef {
                        id,
                        label: "Work".into(),
                        provider: ProviderKind::Adc,
                    },
                    path: Some(adc.clone()),
                    client_id: None,
                    subject: "fixture".into(),
                }],
                saved: vec![ConnectionReference {
                    label: "Development".into(),
                    target: SavedTarget::Google {
                        account: id,
                        project: "sample".into(),
                        location: "west".into(),
                        cluster: "api".into(),
                        endpoint: Endpoint::Dns,
                    },
                }],
                ..Default::default()
            },
        )
        .unwrap();
    let host = Host::at(home.path()).unwrap();
    host.1.block_on(async {
        host.import_file(ProfileFile::Kubeconfig, kube.clone())
            .await
            .unwrap();
        host.import_file(ProfileFile::Adc, adc.clone())
            .await
            .unwrap();
        assert!(
            host.import_file(ProfileFile::OAuth, adc.clone())
                .await
                .is_err()
        );
        host.import_file(ProfileFile::OAuth, client.clone())
            .await
            .unwrap();
        let (custom, valid, _) = host.oauth_status().await.unwrap();
        assert!(custom && valid);
        // The local callback is cancelled without opening a browser or exchanging credentials.
        let issued = host.call(json!({"type":"signInStart"})).await.unwrap();
        let attempt = &issued["attempt"]["id"];
        assert!(attempt.is_string());
        assert_eq!(
            host.call(json!({"type":"signInStatus","attempt":attempt}))
                .await
                .unwrap()["account"],
            Value::Null
        );
        assert_eq!(
            host.call(json!({"type":"signInCancel","attempt":attempt}))
                .await
                .unwrap()["type"],
            "signInCancelled"
        );
        assert!(
            host.call(json!({"type":"signInStatus","attempt":attempt}))
                .await
                .is_err()
        );
        host.reset_oauth().await.unwrap();
        assert!(!host.oauth_status().await.unwrap().0);
        let sources = host.call(json!({"type":"sources"})).await.unwrap();
        assert!(
            sources["sources"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["contexts"][0]["name"] == "test")
        );
        let local = host.call(json!({"type":"localChoices"})).await.unwrap();
        assert_eq!(local["saved"][0]["selection"]["account"], json!(id));
        assert_eq!(local["adc"]["label"], adc.display().to_string());
        assert!(
            host.call(json!({"type":"activateAdc","source":local["adc"]["id"]}))
                .await
                .is_err()
        );
        assert_eq!(
            host.call(json!({"type":"forget","account":id}))
                .await
                .unwrap()["type"],
            "forgotten"
        );
        let profile = Profile::Desktop.load(home.path()).unwrap();
        assert!(profile.accounts.is_empty() && profile.saved.is_empty());
        assert_eq!(profile.kubeconfigs, vec![kube]);
        assert_eq!(fs::read(adc).unwrap(), b"{}");
        assert!(client.is_file());
    });
}

#[test]
fn desktop_recovery_checks_the_selected_binding_and_attempt() {
    use serde_json::json;
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".kube");
    std::fs::create_dir(&dir).unwrap();
    let config = r#"apiVersion: v1
kind: Config
current-context: sample
contexts:
- {name: sample, context: {cluster: fixture, user: test}}
clusters:
- {name: fixture, cluster: {server: https://cluster.invalid}}
users:
- name: test
  user:
    auth-provider:
      name: oidc
      config:
        idp-issuer-url: https://issuer.invalid
        client-id: fixture
        id-token: "expired-marker"
"#;
    std::fs::write(dir.join("config"), config).unwrap();
    let host = Host::at(home.path()).unwrap();
    host.1.block_on(async {
        let sources = host.call(json!({"type":"sources"})).await.unwrap();
        let source = &sources["sources"][0]["id"];
        // The stale snapshot must be rejected before discovery or browser launch.
        let begin =
            json!({"type":"oidcBegin","source":source,"context":"sample","snapshot":"stale"});
        assert_eq!(host.operation(begin).await.unwrap_err(), "oidcFileChanged");
        let attempt = kubecmdr_core::AttemptId::new();
        for kind in ["oidcStatus", "oidcCancel"] {
            let cmd = json!({"type":kind,"attempt":attempt});
            assert_eq!(host.operation(cmd).await.unwrap_err(), "oidcLogin");
        }
        let save = json!({"type":"oidcRetrySave","source":source,"context":"sample"});
        assert_eq!(host.operation(save).await.unwrap()["type"], "oidcDone");
    });
    assert_eq!(std::fs::read_to_string(dir.join("config")).unwrap(), config);
}

#[cfg(all(test, feature = "volume-browser"))]
#[allow(dead_code, unused_imports)]
#[rustfmt::skip]
#[path = "../../../../crates/engine/tests/support/volume_cluster.rs"]
mod volume_cluster;

#[cfg(all(test, feature = "volume-browser"))]
#[test]
fn desktop_volume_browser_uses_one_helper_and_cleans_up() {
    volume_lifecycle(false);
    volume_lifecycle(true);
}
#[cfg(all(test, feature = "volume-browser"))]
fn volume_lifecycle(shutdown: bool) {
    use gpui_pods::volumes::{Offer, Phase};
    use serde_json::json;
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".kube");
    std::fs::create_dir(&dir).unwrap();
    let server = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let api = server.block_on(volume_cluster::start(false, false));
    std::fs::write(dir.join("ca.pem"), &api.ca).unwrap();
    let config = include_str!("../../../../fixtures/local/mixed.yaml")
        .replace("    exec: {command: never-run}", "")
        .replace(
            "https://fixture.invalid",
            &format!("{}, certificate-authority: ca.pem", api.endpoint),
        );
    std::fs::write(dir.join("config"), config).unwrap();
    let host = Host::at(home.path()).unwrap();
    let run = async {
        let sources = host.call(json!({"type":"sources"})).await.unwrap();
        let connected = host.call(first_context(&sources)).await.unwrap();
        let connection = &connected["connection"];
        let reply = host
            .call(json!({"type":"kinds","connection":connection}))
            .await
            .unwrap();
        let kind = reply["kinds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["kind"] == "PersistentVolumeClaim")
            .unwrap();
        let object = json!({"view":{"connection":connection,"resource":kind["id"],"namespace":"ns","generation":9},"namespace":"ns","name":"data","uid":"a"});
        let mut reply = host
            .operation(json!({"type":"inspectVolume","object":object}))
            .await
            .unwrap();
        let offer: Offer = serde_json::from_value(reply["offer"].take()).unwrap();
        assert!(offer.valid(&object, false, None));
        let started = host
            .operation(offer.start(true, false).unwrap())
            .await
            .unwrap();
        let session = crate::volume_session::Session::claim(
            host.clone(),
            started["ticket"].as_str().unwrap().to_owned(),
        )
        .await
        .unwrap();
        let jobs = || {
            api.trace
                .lock()
                .unwrap()
                .iter()
                .filter(|r| r.method == "POST" && r.path.ends_with("/jobs"))
                .count()
        };
        assert_eq!(jobs(), 0);
        let mut feed = session.status().unwrap();
        loop {
            let packet = feed.next_result().await.unwrap();
            assert_eq!(packet.generation, 9);
            let Payload::VolumeStatus { status } = packet.payload else {
                panic!("missing volume status")
            };
            assert!(status.phase != Phase::Ended, "{:?}", status.reason);
            if status.phase == Phase::Ready {
                break;
            }
        }
        assert_eq!(jobs(), 1);
        assert_eq!(
            session.read(9, "/".into(), false).await.unwrap_err(),
            "filesType"
        );
        assert!(session.extend().await.unwrap() > 1800);
        (session, feed)
    };
    let (session, feed) = host.1.block_on(async {
        tokio::time::timeout(std::time::Duration::from_secs(15), run)
            .await
            .unwrap()
    });
    if shutdown {
        host.finish_volumes();
    } else {
        drop(feed);
        assert_eq!(host.1.block_on(session.end()).unwrap()["type"], "released");
    }
    assert!(host.0.volumes.lock().unwrap().is_empty());
    assert!(
        api.trace
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.method == "DELETE" && r.path.contains("/jobs/"))
    );
}
