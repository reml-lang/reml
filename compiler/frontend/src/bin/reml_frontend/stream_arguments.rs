//! Projects streaming arguments onto the existing `StreamSettings` only.
use super::stream_settings::StreamSettings;

pub(super) fn parse_argument<I: Iterator<Item = String>>(
    flag: &str,
    args: &mut I,
    stream_config: &mut StreamSettings,
) -> Result<bool, Box<dyn std::error::Error>> {
    match flag {
        "--streaming" => stream_config.enabled = true,
        "--no-streaming" => stream_config.enabled = false,
        "--stream-resume-hint" => {
            let value = args
                .next()
                .ok_or("--stream-resume-hint は値を伴う必要があります")?;
            stream_config.resume_hint = Some(value);
        }
        "--stream-flow-policy" => {
            let value = args
                .next()
                .ok_or("--stream-flow-policy は値を伴う必要があります")?;
            stream_config.flow_policy = Some(value);
        }
        "--stream-flow-max-lag" => {
            let value = args
                .next()
                .ok_or("--stream-flow-max-lag は値を伴う必要があります")?;
            stream_config.flow_max_lag = Some(value.parse::<u64>().map_err(|_| {
                format!("--stream-flow-max-lag の値 `{value}` は整数ではありません")
            })?);
        }
        "--stream-demand-min-bytes" => {
            let value = args
                .next()
                .ok_or("--stream-demand-min-bytes は値を伴う必要があります")?;
            stream_config.demand_min_bytes = Some(value.parse::<u64>().map_err(|_| {
                format!("--stream-demand-min-bytes の値 `{value}` は整数ではありません")
            })?);
        }
        "--stream-demand-preferred-bytes" => {
            let value = args
                .next()
                .ok_or("--stream-demand-preferred-bytes は値を伴う必要があります")?;
            stream_config.demand_preferred_bytes = Some(value.parse::<u64>().map_err(|_| {
                format!("--stream-demand-preferred-bytes の値 `{value}` は整数ではありません")
            })?);
        }
        "--stream-checkpoint" => {
            let value = args
                .next()
                .ok_or("--stream-checkpoint は値を伴う必要があります")?;
            stream_config.checkpoint = Some(value);
        }
        _ => return Ok(false),
    }
    Ok(true)
}
