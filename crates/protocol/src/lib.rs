use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const VERSION: u32 = 1;
pub const STALE_AFTER_MS: u64 = 5000;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
pub struct Cpu {
    pub usage_percent: Option<f64>,
    pub cores: Vec<Option<f64>>,
    pub temperature_c: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
pub struct Memory {
    #[ts(type = "number | null")]
    pub used_bytes: Option<u64>,
    #[ts(type = "number | null")]
    pub total_bytes: Option<u64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
pub struct Gpu {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub state: String,
    pub usage_percent: Option<f64>,
    #[ts(type = "number | null")]
    pub memory_used_bytes: Option<u64>,
    #[ts(type = "number | null")]
    pub memory_total_bytes: Option<u64>,
    pub temperature_c: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
pub struct Network {
    pub id: String,
    pub is_default: bool,
    pub rx_bytes_per_sec: Option<f64>,
    pub tx_bytes_per_sec: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
pub struct Disk {
    pub id: String,
    pub read_bytes_per_sec: Option<f64>,
    pub write_bytes_per_sec: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
pub struct Sample {
    pub version: u32,
    pub session_id: String,
    #[ts(type = "number")]
    pub sequence: u64,
    #[ts(type = "number")]
    pub timestamp_ms: u64,
    pub hostname: String,
    pub cpu: Cpu,
    pub memory: Memory,
    pub gpus: Vec<Gpu>,
    pub networks: Vec<Network>,
    pub disks: Vec<Disk>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Authenticate { version: u32, token: String },
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Welcome {
        version: u32,
        session_id: String,
        sample_interval_ms: u32,
    },
    Sample {
        sample: Sample,
    },
    Error {
        code: String,
        message: String,
    },
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, TS, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS, PartialEq)]
#[serde(default)]
pub struct ViewerConfig {
    pub address: String,
    pub token: String,
    pub font_scale: f64,
    pub theme: Theme,
    pub gpu_id: String,
    pub network_id: String,
}
impl Default for ViewerConfig {
    fn default() -> Self {
        Self {
            address: "".into(),
            token: "".into(),
            font_scale: 1.0,
            theme: Theme::Dark,
            gpu_id: "".into(),
            network_id: "".into(),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
pub struct ConnectionStatus {
    pub state: String,
    pub message: String,
    pub retry_in_ms: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn example_obeys_wire_contract() {
        let sample: ServerMessage =
            serde_json::from_str(include_str!("../../../schemas/example.json")).unwrap();
        assert!(matches!(
            sample,
            ServerMessage::Sample {
                sample: Sample {
                    version: VERSION,
                    ..
                }
            }
        ));
    }
    #[test]
    fn legacy_config_defaults_to_dark() {
        let config: ViewerConfig =
            serde_json::from_str(r#"{"address":"pc","font_scale":1}"#).unwrap();
        assert_eq!(config.theme, Theme::Dark);
    }
    #[test]
    fn null_is_preserved() {
        let cpu = Cpu {
            usage_percent: None,
            cores: vec![None],
            temperature_c: None,
        };
        assert_eq!(
            serde_json::to_value(cpu).unwrap()["usage_percent"],
            serde_json::Value::Null
        );
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, TS)]
pub struct KeepAwakeStatus {
    pub active: bool,
    pub message: String,
}
