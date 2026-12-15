use super::super::graph::Node;
use super::*;

fn decode(nodes: Ptr) -> Result<Vec<Node>, Error> {
    if !nodes.is_null()
        && !matches!(
            unsafe { crate::reml_get_type_tag(nodes) },
            crate::REML_TAG_ARRAY | crate::REML_TAG_LIST
        )
    {
        return Err(Error::Invalid);
    }
    unsafe { crate::collections_list_abi::runtime_collect_ptr_list(nodes) }
        .into_iter()
        .take(65)
        .map(|item| {
            Ok(Node {
                owner: number(field(item, c"owner")?)?,
                key: number(field(item, c"key")?)?,
                kind: number(field(item, c"kind")?)?,
                source: number(field(item, c"source")?)?,
                other: number(field(item, c"other")?)?,
                value: float(field(item, c"value")?)?,
                low: float(field(item, c"low")?)?,
                high: float(field(item, c"high")?)?,
                step: float(field(item, c"step")?)?,
                first: number(field(item, c"first")?)?,
                second: number(field(item, c"second")?)?,
                third: number(field(item, c"third")?)?,
            })
        })
        .collect()
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_check_graph_v1(session: Ptr, nodes: Ptr, frames: Ptr) -> Ptr {
    boundary(|| {
        let nodes = decode(nodes)?;
        let issue = with_session(session, |s| Ok(s.graph_issue(&nodes, number(frames)?)))?;
        Ok(unsafe { crate::reml_box_i64(issue as i64) })
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_synth_v1(
    session: Ptr,
    nodes: Ptr,
    frames: Ptr,
    options: Ptr,
) -> Ptr {
    boundary(|| {
        let nodes = decode(nodes)?;
        let voice = with_session(session, |s| s.synth(nodes, number(frames)?, cue(options)?))?;
        register(Handle::Voice(voice))
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_control_v1(session: Ptr, voice: Ptr, change: Ptr) -> Ptr {
    boundary(|| {
        let voice = match owners().get(&(voice as usize)) {
            Some(Handle::Voice(v)) => *v,
            _ => return Err(Error::StaleId),
        };
        let change = super::super::graph::Change {
            owner: number(field(change, c"owner")?)?,
            key: number(field(change, c"key")?)?,
            kind: number(field(change, c"kind")?)?,
            value: float(field(change, c"value")?)?,
            frames: number(field(change, c"frames")?)?,
        };
        with_session(session, |s| s.control(voice, change))?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_adjust_v1(
    session: Ptr,
    voice: Ptr,
    node: Ptr,
    value: Ptr,
) -> Ptr {
    boundary(|| {
        let voice = match owners().get(&(voice as usize)) {
            Some(Handle::Voice(v)) => *v,
            _ => return Err(Error::StaleId),
        };
        with_session(session, |s| s.adjust(voice, number(node)?, float(value)?))?;
        Ok(null_mut())
    })
}
