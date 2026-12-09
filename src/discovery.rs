//! Finding the control-server port of a particular UA plug-in instance.
//!
//! Every UA instance opens a listening TCP port inside reaper.exe (captures/ws-008: still
//! listening with the window closed). The server reports which plug-in it is (/effect
//! plugin_id) but nothing that ties it to a track, so:
//! 1. list reaper.exe's own listening ports and ask each one what it is (cached);
//! 2. keep those whose plugin_id matches the REAPER FX;
//! 3. if more than one, compare REAPER's parameter values with each candidate's control
//!    values (a "signature") and take the clear winner;
//! 4. remember FX GUID -> port for the rest of the session.

use crate::host::Wanted;
use crate::uapw::{self, Client, EffectInfo};
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, MutexGuard};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows::Win32::Networking::WinSock::AF_INET;
use windows::Win32::System::Threading::GetCurrentProcessId;

#[derive(Default)]
struct Cache {
    /// port -> what is behind it (None = not a UA server).
    ports: HashMap<u16, Option<EffectInfo>>,
    /// FX GUID -> port.
    by_guid: HashMap<String, u16>,
}

/// Shared by the worker threads.
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Cache::default()));

fn cache() -> MutexGuard<'static, Cache> {
    CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

/// TCP ports this process (reaper.exe) is listening on.
pub fn own_listening_ports() -> Vec<u16> {
    let pid = unsafe { GetCurrentProcessId() };
    let mut size = 0u32;
    let mut buf: Vec<u8> = Vec::new();
    for _ in 0..4 {
        let rc = unsafe {
            GetExtendedTcpTable(
                if buf.is_empty() { None } else { Some(buf.as_mut_ptr() as *mut _) },
                &mut size,
                false,
                AF_INET.0 as u32,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if rc == ERROR_INSUFFICIENT_BUFFER.0 {
            buf = vec![0u8; size as usize + 1024];
            continue;
        }
        if rc != NO_ERROR.0 {
            return Vec::new();
        }
        break;
    }
    if buf.is_empty() {
        return Vec::new();
    }
    let table = unsafe { &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID) };
    let rows: &[MIB_TCPROW_OWNER_PID] =
        unsafe { std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize) };
    let mut ports: Vec<u16> = rows
        .iter()
        .filter(|r| r.dwOwningPid == pid)
        .map(|r| u16::from_be((r.dwLocalPort & 0xFFFF) as u16))
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

/// Ask every listening port what it is; returns the UA ones. Results are cached per port.
pub fn ua_servers() -> Vec<(u16, EffectInfo)> {
    let ports = own_listening_ports();
    {
        let mut c = cache();
        let live: HashSet<u16> = ports.iter().copied().collect();
        c.ports.retain(|p, _| live.contains(p));
        c.by_guid.retain(|_, p| live.contains(p));
        for p in ports {
            if !c.ports.contains_key(&p) {
                let info = Client::connect(p).ok().and_then(|mut cl| uapw::effect_info(&mut cl).ok());
                c.ports.insert(p, info);
            }
        }
        c.ports
            .iter()
            .filter_map(|(p, i)| i.clone().map(|i| (*p, i)))
            .collect()
    }
}

/// How we picked the port; kept for the diagnostic capture.
#[derive(Debug, Default, Clone)]
pub struct Report {
    pub candidates: Vec<(u16, String)>,
    pub scores: Vec<(u16, f64, usize)>,
    pub method: String,
}

/// Find and connect to the server behind this REAPER FX. Runs on a worker thread.
pub fn connect(target: &Wanted, report: &mut Report) -> Result<(Client, EffectInfo), String> {
    // Cached mapping, verified.
    if let Some(port) = cache().by_guid.get(&target.guid).copied() {
        if let Ok(mut cl) = Client::connect(port) {
            if let Ok(info) = uapw::effect_info(&mut cl) {
                if info.plugin_id == target.plugin_id {
                    report.method = format!("remembered port {port}");
                    return Ok((cl, info));
                }
            }
        }
        cache().by_guid.remove(&target.guid);
    }

    let servers = ua_servers();
    let mut candidates: Vec<(u16, EffectInfo)> =
        servers.into_iter().filter(|(_, i)| i.plugin_id == target.plugin_id).collect();
    candidates.sort_by_key(|(p, _)| *p);
    report.candidates = candidates.iter().map(|(p, i)| (*p, i.name.clone())).collect();

    // Ports already claimed by other FX in this session can't be ours.
    let claimed: HashSet<u16> = cache()
        .by_guid
        .iter()
        .filter(|(g, _)| **g != target.guid)
        .map(|(_, p)| *p)
        .collect();
    let unclaimed: Vec<&(u16, EffectInfo)> =
        candidates.iter().filter(|(p, _)| !claimed.contains(p)).collect();

    let chosen: u16 = match (candidates.len(), unclaimed.len()) {
        (0, _) => {
            return Err(format!(
                "Could not find the control connection for {}. The plug-in may still be loading; try again in a moment.",
                target.fx_name
            ))
        }
        (1, _) => {
            report.method = "only instance of this plug-in".into();
            candidates[0].0
        }
        (_, 1) => {
            report.method = "only instance not already matched to another track".into();
            unclaimed[0].0
        }
        _ => match_by_signature(target, &candidates, report)?,
    };

    let mut cl = Client::connect(chosen).map_err(|e| format!("Could not connect: {e}"))?;
    let info = uapw::effect_info(&mut cl).map_err(|e| format!("Could not read the plug-in: {e}"))?;
    cache().by_guid.insert(target.guid.clone(), chosen);
    Ok((cl, info))
}

fn match_by_signature(
    target: &Wanted,
    candidates: &[(u16, EffectInfo)],
    report: &mut Report,
) -> Result<u16, String> {
    let host: HashMap<String, f64> = target
        .host_params
        .iter()
        .map(|(n, v, _)| (n.to_lowercase(), *v))
        .collect();
    let mut scores = Vec::new();
    for (port, _) in candidates {
        let Ok(mut cl) = Client::connect(*port) else { continue };
        let Ok(controls) = uapw::load_controls(&mut cl) else { continue };
        let mut total = 0.0;
        let mut matched = 0usize;
        for c in &controls {
            if let Some(v) = host.get(&c.name.to_lowercase()) {
                total += (v - c.normalized).abs();
                matched += 1;
            }
        }
        if matched > 0 {
            scores.push((*port, total / matched as f64, matched));
        }
    }
    scores.sort_by(|a, b| a.1.total_cmp(&b.1));
    report.scores = scores.clone();
    report.method = "settings comparison".into();
    match scores.as_slice() {
        [best] => Ok(best.0),
        [best, second, ..] if second.1 - best.1 > 1e-4 => Ok(best.0),
        _ => Err(format!(
            "There are {} instances of {} with identical settings, so I can't tell which one is on this track yet. Change any control on this one and try again.",
            candidates.len(),
            target.fx_name
        )),
    }
}
