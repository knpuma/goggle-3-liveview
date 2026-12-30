use crate::engine::{Profile, Res, err, home};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Grid {
    pub title: String,
    pub names: [String; 4],
    #[serde(skip)]
    pub ids: [String; 4],
    pub colors: [usize; 4],
    pub visible: [bool; 4],
}
impl Default for Grid {
    fn default() -> Self {
        Self {
            title: String::new(),
            names: std::array::from_fn(|i| format!("Pilot {}", i + 1)),
            ids: Default::default(),
            colors: [0, 1, 2, 3],
            visible: [true; 4],
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub es: bool,
    pub grid: Grid,
    pub layouts: Vec<Grid>,
    pub profile: Profile,
    pub overlays: u8,
}
fn dir() -> PathBuf {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join("AppData/Local"))
            .join("Goggle 3 LiveView")
    } else {
        home().join("Library/Application Support/FPV Studio")
    }
}
impl Prefs {
    fn decode(data: &[u8]) -> Option<Self> {
        // Old settings used "direct" (off by default). A missing "automatic"
        // selects the new default, except for an explicit HEVC choice.
        let mut prefs: Self = serde_json::from_slice(data).ok()?;
        if prefs.profile.hevc {
            prefs.profile.direct = false;
        }
        Some(prefs)
    }
    pub fn load() -> Self {
        if let Ok(data) = std::fs::read(dir().join("settings.json")) {
            if let Some(s) = Self::decode(&data) {
                return s;
            }
        }
        let mut s = Prefs {
            es: std::env::var("LANG").unwrap_or_default().starts_with("es"),
            ..Default::default()
        };
        #[cfg(target_os = "macos")]
        let old = std::process::Command::new("/usr/bin/defaults")
            .args(["export", "org.goggles3mac.app", "-"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| mac_values(&o.stdout));
        #[cfg(windows)]
        let old = std::fs::read(dir().join("studio.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        if let Some(old) = old {
            s.import(old);
        }
        s
    }
    fn import(&mut self, old: serde_json::Value) {
        let s = self;
        s.es = old["Spanish"]
            .as_bool()
            .or_else(|| old["language"].as_str().map(|l| l == "es"))
            .unwrap_or(s.es);
        for i in 0..4 {
            if let Some(n) = old["Names"][i]
                .as_str()
                .or_else(|| old[format!("pilot-{i}")].as_str())
            {
                s.grid.names[i] = n.chars().take(32).collect()
            }
            if let Some(c) = ["mint", "blue", "amber", "purple", "pink", "white"]
                .iter()
                .position(|k| old[format!("pilot-color-{i}")] == *k)
            {
                s.grid.colors[i] = c
            }
        }
        if let Some(active) = pilots(&old["Current"]) {
            s.grid = active;
        }
        for layout in old["Layouts"].as_array().into_iter().flatten() {
            let Some(name) = layout["title"]
                .as_str()
                .or_else(|| layout["Name"].as_str())
                .filter(|n| !n.trim().is_empty())
            else {
                continue;
            };
            if let Some(mut g) = pilots(&layout["Pilots"]).or_else(|| pilots(&layout["pilots"])) {
                g.title = name.to_string();
                s.layouts.push(g)
            }
        }
        let p = &mut s.profile;
        p.hevc = old["recordingCodec"] == "H.265" || old["Profile"]["Codec"] == 1;
        p.direct = !p.hevc;
        p.quality = if old["recordingQuality"] == "high" || old["Profile"]["Quality"] == 2 {
            2
        } else if old["recordingQuality"] == "compact" || old["Profile"]["Quality"] == 1 {
            0
        } else {
            1
        };
        p.auto = old["autoRecord"] == true || old["AutoRecord"] == true;
        p.hardware = old["hardwareDecoding"] != false && old["HardwareDecoding"] != false;
        p.replay = old["instantReplay"] == true || old["InstantReplay"] == true;
        p.low = old["lowLatency"] == true || old["LowLatency"] == true;
        p.minutes = old["segmentMinutes"]
            .as_u64()
            .or_else(|| old["Profile"]["SegmentMinutes"].as_u64())
            .filter(|v| matches!(v, 5 | 10))
            .unwrap_or_default() as u32;
    }
    pub fn save(&self) -> Res<()> {
        std::fs::create_dir_all(dir()).map_err(err)?;
        let tmp = dir().join(format!("settings-{}.tmp", std::process::id()));
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(err)?).map_err(err)?;
        std::fs::rename(tmp, dir().join("settings.json")).map_err(err)
    }
}

fn pilots(value: &serde_json::Value) -> Option<Grid> {
    let all = value.as_array()?;
    if all.len() != 4 {
        return None;
    }
    let mut grid = Grid::default();
    let mut used = [false; 4];
    for (i, pilot) in all.iter().enumerate() {
        let pos = pilot["Position"].as_u64().unwrap_or(i as u64) as usize;
        if pos >= 4 || used[pos] {
            return None;
        }
        used[pos] = true;
        grid.names[pos] = pilot["Name"]
            .as_str()
            .or_else(|| pilot["name"].as_str())?
            .to_string();
        grid.colors[pos] = if let Some(n) = pilot["Color"].as_u64() {
            *[0, 1, 2, 3, 4, 6, 7, 5].get(n as usize)?
        } else {
            ["mint", "blue", "amber", "purple", "pink", "white"]
                .iter()
                .position(|k| pilot["color"] == *k)?
        };
    }
    Some(grid)
}

#[cfg(target_os = "macos")]
fn mac_values(bytes: &[u8]) -> Option<serde_json::Value> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    fn convert(bytes: &[u8], args: &[&str]) -> Option<Vec<u8>> {
        let mut c = Command::new("/usr/bin/plutil")
            .args(args)
            .args(["-o", "-", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut pipe = c.stdin.take()?;
        let output = std::thread::scope(|scope| {
            scope.spawn(move || pipe.write_all(bytes));
            c.wait_with_output().ok()
        })?;
        output.status.success().then_some(output.stdout)
    }
    let raw = convert(bytes, &["-extract", "pilotProfiles", "raw"]);
    let cleaned = if raw.is_some() {
        convert(bytes, &["-remove", "pilotProfiles"])?
    } else {
        bytes.to_vec()
    };
    let mut prefs: serde_json::Value =
        serde_json::from_slice(&convert(&cleaned, &["-convert", "json"])?).ok()?;
    if let Some(data) = raw.and_then(|r| STANDARD.decode(std::str::from_utf8(&r).ok()?.trim()).ok())
    {
        if let Ok(profiles) = serde_json::from_slice(&data) {
            prefs["Layouts"] = profiles
        }
    }
    Some(prefs)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_migration_and_manual_choices() {
        for old in [
            r#"{}"#,
            r#"{"profile":{"direct":false,"hevc":false}}"#,
            r#"{"profile":{"direct":true,"hevc":false}}"#,
        ] {
            let prefs = Prefs::decode(old.as_bytes()).unwrap();
            assert!(prefs.profile.direct && !prefs.profile.hevc);
        }
        let old = Prefs::decode(br#"{"profile":{"direct":true,"hevc":true}}"#).unwrap();
        assert!(!old.profile.direct && old.profile.hevc);
        for (auto, hevc) in [(true, false), (false, false), (false, true)] {
            let mut s = Prefs::default();
            s.profile.direct = auto;
            s.profile.hevc = hevc;
            let saved = Prefs::decode(&serde_json::to_vec(&s).unwrap()).unwrap();
            assert_eq!((saved.profile.direct, saved.profile.hevc), (auto, hevc));
        }
    }
    #[test]
    fn windows_positions() {
        let mut prefs = Prefs::default();
        prefs.import(
            serde_json::json!({"Spanish":true,"Profile":{"Quality":1,"Codec":1},"Current":[
            {"Name":"A","Color":0,"Position":3},{"Name":"B","Color":7,"Position":1},
            {"Name":"C","Color":6,"Position":0},{"Name":"D","Color":2,"Position":2}]}),
        );
        assert_eq!(prefs.grid.names, ["C", "B", "D", "A"]);
        assert_eq!(prefs.grid.colors, [7, 5, 2, 0]);
        assert!(prefs.es && prefs.profile.hevc);
        prefs.grid.ids[2] = "dji:transient".into();
        assert!(!serde_json::to_string(&prefs).unwrap().contains("transient"));
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn mac_profiles() {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let json = serde_json::json!([{"title":"Race","pilots":vec![serde_json::json!({"color":"amber","name":"A"});4]}]);
        let encoded = STANDARD.encode(json.to_string());
        let xml = format!(
            r#"<plist version="1.0"><dict><key>language</key><string>es</string><key>pilotProfiles</key><data>{encoded}</data></dict></plist>"#
        );
        let mut prefs = Prefs::default();
        prefs.import(mac_values(xml.as_bytes()).unwrap());
        assert!(prefs.es);
        assert_eq!(prefs.layouts[0].title, "Race");
        assert_eq!(prefs.layouts[0].colors, [2; 4]);
    }
}
