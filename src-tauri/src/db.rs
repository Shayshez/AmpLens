//! Model catalogs (amps, drives, cabs): the bundled data/*.json plus optional user
//! files in the app's config folder (amps.user.json, drives.user.json, cabs.user.json)
//! whose entries override or add to the bundled ones.

use fractal_sysex::name_key;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Amp,
    Drive,
    Cab,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Amp => "amp",
            Kind::Drive => "drive",
            Kind::Cab => "cab",
        }
    }
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "amp" => Some(Kind::Amp),
            "drive" => Some(Kind::Drive),
            "cab" => Some(Kind::Cab),
            _ => None,
        }
    }
    fn files(self) -> (&'static str, &'static str, &'static str, &'static str) {
        // (bundled entries, bundled type list, user entries file, user type list file)
        match self {
            Kind::Amp => (
                include_str!("../../data/amps.json"),
                include_str!("../../data/amp_types.json"),
                "amps.user.json",
                "amp_types.user.json",
            ),
            Kind::Drive => (
                include_str!("../../data/drives.json"),
                include_str!("../../data/drive_types.json"),
                "drives.user.json",
                "drive_types.user.json",
            ),
            Kind::Cab => (
                include_str!("../../data/cabs.json"),
                include_str!("../../data/cab_types.json"),
                "cabs.user.json",
                "cab_types.user.json",
            ),
        }
    }
}

pub struct Catalog {
    by_key: HashMap<String, Value>,
    /// Model names in the unit's internal order (the parameter value indexes this).
    pub types: Vec<String>,
}

fn entries(json: &str) -> Vec<Value> {
    serde_json::from_str::<Value>(json)
        .ok()
        .and_then(|v| v.get("amps").and_then(|a| a.as_array()).cloned())
        .unwrap_or_default()
}

pub fn string_list(json: &str, field: &str) -> Vec<String> {
    serde_json::from_str::<Value>(json)
        .ok()
        .and_then(|v| v.get(field).and_then(|n| n.as_array()).cloned())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

impl Catalog {
    pub fn load(kind: Kind, config_dir: Option<&Path>) -> Self {
        let (bundled, types_json, user_file, user_types_file) = kind.files();
        let mut by_key: HashMap<String, Value> = HashMap::new();
        let mut add = |list: Vec<Value>| {
            for e in list {
                let Some(name) = e.get("name").and_then(|n| n.as_str()) else { continue };
                let key = name_key(name);
                match (by_key.get_mut(&key), e.as_object()) {
                    (Some(Value::Object(old)), Some(new)) => {
                        for (k, v) in new {
                            old.insert(k.clone(), v.clone());
                        }
                    }
                    _ => {
                        by_key.insert(key, e.clone());
                    }
                }
                if let Some(aliases) = e.get("aliases").and_then(|a| a.as_array()) {
                    for a in aliases.iter().filter_map(|a| a.as_str()) {
                        by_key.entry(name_key(a)).or_insert_with(|| e.clone());
                    }
                }
            }
        };
        add(entries(bundled));
        if let Some(text) = config_dir.and_then(|d| std::fs::read_to_string(d.join(user_file)).ok()) {
            add(entries(&text));
        }
        let user_types = config_dir
            .and_then(|d| std::fs::read_to_string(d.join(user_types_file)).ok())
            .map(|t| string_list(&t, "names"))
            .filter(|v| !v.is_empty());
        let types = user_types.unwrap_or_else(|| string_list(types_json, "names"));
        Catalog { by_key, types }
    }

    pub fn lookup(&self, model_name: &str) -> Option<Value> {
        if model_name.trim().is_empty() {
            return None;
        }
        self.by_key.get(&name_key(model_name)).cloned()
    }
}

pub struct Catalogs {
    pub amps: Catalog,
    pub drives: Catalog,
    pub cabs: Catalog,
    /// Mic names for the cab block's mic parameters.
    pub mics: Vec<String>,
}

impl Catalogs {
    pub fn load(config_dir: Option<&Path>) -> Self {
        Catalogs {
            amps: Catalog::load(Kind::Amp, config_dir),
            drives: Catalog::load(Kind::Drive, config_dir),
            cabs: Catalog::load(Kind::Cab, config_dir),
            mics: string_list(include_str!("../../data/cab_types.json"), "mics"),
        }
    }

    pub fn get(&self, kind: Kind) -> &Catalog {
        match kind {
            Kind::Amp => &self.amps,
            Kind::Drive => &self.drives,
            Kind::Cab => &self.cabs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amp_catalog_matches_device_names() {
        let c = Catalog::load(Kind::Amp, None);
        assert!(c.lookup("Plexi 2204").unwrap()["based_on"].as_str().unwrap().contains("2204"));
        assert!(c.lookup("usa mk v red iic+ bright").is_some());
        assert!(c.lookup("Not A Real Amp").is_none());
        assert_eq!(c.types.len(), 336);
        assert_eq!(c.types[29], "Euro Blue");
        let missing: Vec<_> = c.types.iter().filter(|n| c.lookup(n).is_none()).collect();
        assert!(missing.len() <= 1, "amps without data: {missing:?}");
    }

    #[test]
    fn drive_and_cab_catalogs() {
        let all = Catalogs::load(None);
        assert_eq!(all.drives.types.len(), 87);
        assert_eq!(all.drives.lookup("Rat Distortion").unwrap()["based_on"], "Pro Co RAT");
        assert_eq!(all.drives.lookup("klone chiron").unwrap()["based_on"], "Klon Centaur");
        let with_data = all.drives.types.iter().filter(|n| all.drives.lookup(n).is_some()).count();
        assert!(with_data >= 75, "only {with_data} drives have data");
        assert_eq!(all.cabs.types.len(), 66);
        assert!(all.cabs.lookup(&all.cabs.types[0]).is_some());
        assert_eq!(all.mics.len(), 4);
    }
}
