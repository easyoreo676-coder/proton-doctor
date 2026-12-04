use crate::cmd::{self, Outcome, Program};
use serde::Serialize;

#[derive(Serialize)]
pub struct ProtonDb {
    pub appid: u32,
    pub tier: Option<String>,
    pub trending: Option<String>,
    pub best: Option<String>,
    pub reports: u64,
    pub confidence: Option<String>,
    pub url: String,
}

pub fn protondb(appid: u32) -> Result<ProtonDb, String> {
    if !crate::store::settings().online {
        return Err("Online lookups are off. Turn them on in Settings to see ProtonDB ratings.".into());
    }
    let url = cmd::url(&cmd::Link::ProtonDb(appid));
    let text = match cmd::run(Program::ProtonDb(appid)) {
        Outcome::Done { code: Some(0), stdout } => stdout,
        Outcome::Done { .. } => return Ok(ProtonDb { appid, tier: None, trending: None, best: None, reports: 0, confidence: None, url }),
        Outcome::Missing => return Err("Neither curl nor wget is installed, so ProtonDB cannot be reached.".into()),
        Outcome::Timeout | Outcome::Signal(_) => return Err("ProtonDB did not answer. Check your internet connection.".into()),
    };
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|_| "ProtonDB sent an answer Proton Doctor does not understand.")?;
    let s = |k: &str| v[k].as_str().map(String::from);
    Ok(ProtonDb { appid, tier: s("tier"), trending: s("trendingTier"), best: s("bestReportedTier"), reports: v["total"].as_u64().unwrap_or(0), confidence: s("confidence"), url })
}
