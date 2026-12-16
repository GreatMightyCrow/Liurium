//! Which coding agents could start now (M5-006). Starting, answering and stopping one
//! come with the first real provider (M5-007).

use serde::Serialize;

use super::{CommandError, projects::blocking};
use crate::agents::{AgentProvider, Availability, Provider, provider::NotBuilt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "AgentStatus.ts"))]
pub struct AgentStatus {
    pub provider: AgentProvider,
    pub availability: Availability,
}

/// The agents of this build, in the order the page shows them.
const PROVIDERS: &[(AgentProvider, &dyn Provider)] = &[(AgentProvider::ClaudeCode, &NotBuilt)];

fn status(providers: &[(AgentProvider, &dyn Provider)]) -> Vec<AgentStatus> {
    providers
        .iter()
        .map(|(provider, program)| AgentStatus {
            provider: *provider,
            availability: program.availability(),
        })
        .collect()
}

#[tauri::command]
pub async fn agent_availability() -> Result<Vec<AgentStatus>, CommandError> {
    blocking(|| Ok(status(PROVIDERS))).await
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Found(Availability);

    impl Provider for Found {
        fn availability(&self) -> Availability {
            self.0
        }

        fn start(
            &self,
            _: &crate::agents::provider::Request,
            _: crate::agents::session::EventSink,
        ) -> Result<
            Box<dyn crate::agents::provider::RunningAgent>,
            crate::agents::provider::NotStarted,
        > {
            unreachable!("asking must not start anything")
        }
    }

    #[test]
    fn this_build_runs_no_agent_yet() {
        assert_eq!(
            status(PROVIDERS),
            [AgentStatus {
                provider: AgentProvider::ClaudeCode,
                availability: Availability::NotSupported,
            }]
        );
    }

    #[test]
    fn each_missing_prerequisite_reaches_the_page_by_its_name() {
        for (availability, name) in [
            (Availability::Ready, "ready"),
            (Availability::NotInstalled, "notInstalled"),
            (Availability::TooOld, "tooOld"),
            (Availability::NotSignedIn, "notSignedIn"),
            (Availability::CheckFailed, "checkFailed"),
            (Availability::NotSupported, "notSupported"),
        ] {
            let found = status(&[(AgentProvider::ClaudeCode, &Found(availability))]);
            assert_eq!(
                serde_json::to_value(found).expect("json"),
                serde_json::json!([{ "provider": "claudeCode", "availability": name }])
            );
        }
    }
}
