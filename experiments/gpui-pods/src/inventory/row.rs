//! Keep the model's projected values, but drop fields the virtual table never uses.
//! The selected inspector has its own object for detailed port and container information.
use kubecmdr_model::{ContainerIndicator, SecretSummary};

pub struct Row {
    pub uid: String,
    pub namespace: Option<String>,
    pub name: String,
    pub claim_namespace: Option<String>,
    pub claim_name: Option<String>,
    pub created_at: Option<String>,
    pub age_seconds: Option<u64>,
    pub ready: Option<String>,
    pub status: String,
    pub list_status: Option<Box<ListStatus>>,
    pub restarts: Option<u64>,
    pub pod: Option<Pod>,
    pub node: Option<Box<super::nodes::Node>>,
    pub service: Option<Box<Addresses>>,
    pub configuration: Option<Box<Configuration>>,
}
// Column labels are shared by the inventory, even before the first result.
pub struct Configuration {
    pub values: Box<[String]>,
    pub secret: Option<Box<SecretSummary>>,
}
pub struct ListStatus {
    pub label: String,
    pub condition: Option<String>,
}
impl Row {
    pub(super) fn key(&self) -> String {
        format!(
            "{}/{}",
            self.namespace.as_deref().unwrap_or_default(),
            self.name
        )
    }
}
pub struct Pod {
    // One TCP port per label, zero for non-forwardable protocols. Avoid
    // retaining three additional strings per port in large Pod inventories.
    #[cfg(feature = "port-forwards")]
    pub tcp: Box<[u16]>,
    pub containers: Box<[ContainerIndicator]>,
}
pub struct Addresses {
    #[cfg(feature = "port-forwards")]
    pub port_entries: Box<[kubecmdr_model::PortEntry]>,
    pub cluster_ip: String,
    pub external_ip: String,
}
impl From<kubecmdr_model::Row> for Row {
    fn from(row: kubecmdr_model::Row) -> Self {
        Self {
            uid: row.uid,
            namespace: row.namespace,
            name: row.name,
            claim_namespace: row.claim_namespace,
            claim_name: row.claim_name,
            created_at: row.created_at,
            age_seconds: row.age_seconds,
            ready: row.ready,
            node: row.node.map(|fields| {
                Box::new(super::nodes::Node::new(fields, row.status == "Terminating"))
            }),
            status: row.status,
            list_status: row.list_status.map(|s| {
                Box::new(ListStatus {
                    label: s.label,
                    condition: s.condition_status,
                })
            }),
            restarts: row.restarts,
            pod: row.pod.map(|p| Pod {
                #[cfg(feature = "port-forwards")]
                tcp: p
                    .port_entries
                    .iter()
                    .map(|p| if p.protocol == "TCP" { p.port } else { 0 })
                    .collect(),
                containers: p.containers.into_boxed_slice(),
            }),
            service: row.service.map(|s| {
                Box::new(Addresses {
                    #[cfg(feature = "port-forwards")]
                    port_entries: s.port_entries.into_boxed_slice(),
                    cluster_ip: s.cluster_ip,
                    external_ip: s.external_ip,
                })
            }),
            configuration: row.configuration.map(|config| {
                Box::new(Configuration {
                    values: config.cells.into_iter().map(|cell| cell.value).collect(),
                    secret: config.secret.map(Box::new),
                })
            }),
        }
    }
}
