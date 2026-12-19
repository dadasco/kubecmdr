//! Keep the model's projected values, but drop fields the virtual table never uses.
//! The selected inspector has its own object for detailed port and container information.
use kubecmdr_model::{Configuration, ContainerIndicator, NodeFields};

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
    pub list_label: Option<String>,
    pub restarts: Option<u64>,
    pub pod: Option<Pod>,
    pub node: Option<Box<NodeFields>>,
    pub service: Option<Box<Addresses>>,
    pub configuration: Option<Box<Configuration>>,
}
pub struct Pod {
    pub containers: Box<[ContainerIndicator]>,
}
pub struct Addresses {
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
            status: row.status,
            list_label: row.list_status.map(|s| s.label),
            restarts: row.restarts,
            pod: row.pod.map(|p| Pod {
                containers: p.containers.into_boxed_slice(),
            }),
            node: row.node.map(Box::new),
            service: row.service.map(|s| {
                Box::new(Addresses {
                    cluster_ip: s.cluster_ip,
                    external_ip: s.external_ip,
                })
            }),
            configuration: row.configuration.map(Box::new),
        }
    }
}
