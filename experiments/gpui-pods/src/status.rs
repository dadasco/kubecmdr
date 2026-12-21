//! Match the React explorer's condition polarity and StatusBadge fallback.
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Good,
    Warning,
    Bad,
    Unknown,
}

#[derive(Clone, Copy)]
pub struct Status<'a> {
    pub label: &'a str,
    pub condition: Option<&'a str>,
}

impl<'a> Status<'a> {
    pub fn phase(label: &'a str) -> Self {
        Self {
            label,
            condition: None,
        }
    }

    pub fn description(self) -> Option<String> {
        self.condition.map(|value| {
            let value = if value.is_empty() { "Unknown" } else { value };
            format!("{}: {value}", self.label)
        })
    }

    pub fn tone(self) -> Tone {
        use Tone::*;
        if let Some(value) = self.condition {
            let negative = matches!(self.label, "Degraded" | "Failed" | "Stalled");
            return match value {
                "True" | "False" if (value == "True") != negative => Good,
                "True" | "False" => Bad,
                _ => Unknown,
            };
        }
        // Evaluate only visible badges. In particular a Warning event can
        // contain a failure reason without being a failed resource.
        static RULES: LazyLock<[(Regex, Tone); 4]> = LazyLock::new(|| {
            [
                (r"(?i)^(Running|Ready|Active|Bound|Available|Succeeded|Complete|Completed|Scheduled|Accepted)$", Good),
                (r"(?i)^Warning(:|$)", Warning),
                (r"(?i)ErrImagePull|Failed|BackOff|Error|Not.?Ready|Lost|Unhealthy|Evicted|Rejected|Degraded|Stalled|OOMKilled", Bad),
                (r"(?i)^(Pending|PodInitializing|Init:ContainerCreating|Progressing|Suspended|Reconciling|Terminating|Mixed|Unresolved|Waiting|ContainerCreating)(:|$)", Warning),
            ].map(|(pattern, tone)| (Regex::new(pattern).unwrap(), tone))
        });
        RULES
            .iter()
            .find(|(re, _)| re.is_match(self.label))
            .map_or(Unknown, |(_, tone)| *tone)
    }
}
