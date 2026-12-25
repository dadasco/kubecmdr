use serde_json::Value;
pub const TABS: [&str; 10] = [
    "Overview",
    "Containers",
    "Networking",
    "Storage",
    "Scheduling",
    "Events",
    "Metrics",
    "Logs",
    "Files",
    "YAML",
];
pub struct Inspector {
    pub pod: Value,
    pub time: u64,
    pub error: Option<String>,
    pub tab: &'static str,
    pub expanded: bool,
    pub metadata: bool,
    pub container: usize,
    pub previous: bool,
    pub metric_time: u64,
    pub memory: bool,
    pub yaml: String,
}
impl Inspector {
    pub fn new(pod: &Value, time: u64) -> Self {
        Self {
            pod: pod.clone(),
            time,
            error: None,
            tab: TABS[0],
            expanded: false,
            metadata: false,
            container: 0,
            previous: false,
            metric_time: time,
            memory: false,
            yaml: yaml(pod, 0),
        }
    }
    pub fn refresh(&mut self, result: Result<&Value, String>, time: u64) {
        match result {
            Ok(pod)
                if pod["metadata"]["uid"] == self.pod["metadata"]["uid"] && time >= self.time =>
            {
                self.pod = pod.clone();
                self.time = time;
                self.error = None;
                self.yaml = yaml(pod, 0);
                self.container = 0;
            }
            Ok(_) => {}
            Err(e) => self.error = Some(e),
        }
    }
}
// The fixture schema has only plain Kubernetes field names. Quote scalar
// strings with JSON escaping, which is also valid in YAML double quotes.
fn yaml(value: &Value, indent: usize) -> String {
    let mut out = String::new();
    let mut append = |key: &str, v: &Value| {
        out.push_str(&" ".repeat(indent));
        out.push_str(key);
        if v.as_array().is_some_and(|a| !a.is_empty())
            || v.as_object().is_some_and(|o| !o.is_empty())
        {
            out.push('\n');
            out.push_str(&yaml(v, indent + 2))
        } else {
            out.push(' ');
            out.push_str(&v.to_string());
            out.push('\n')
        }
    };
    if let Some(obj) = value.as_object() {
        for (k, v) in obj {
            append(&format!("{k}:"), v)
        }
    } else if let Some(items) = value.as_array() {
        for v in items {
            append("-", v)
        }
    }
    out
}
