//! Vietnamese or English, for each program.

use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct Modes {
    /// Off: there is a single mode
    pub enabled: bool,
    /// For the programs where the user has never switched
    pub general: bool,
    programs: HashMap<String, bool>,
}

impl Modes {
    pub fn new(enabled: bool, general: bool, programs: impl IntoIterator<Item = (String, bool)>) -> Modes {
        Modes { enabled, general, programs: programs.into_iter().collect() }
    }

    /// The mode of a program that becomes active. None: it stays as it is.
    pub fn wanted(&self, exe: &str) -> Option<bool> {
        (self.enabled && !exe.is_empty()).then(|| self.programs.get(exe).copied().unwrap_or(self.general))
    }

    /// The user has switched there. Returns true if it is to be remembered for this program.
    pub fn switched(&mut self, exe: &str, vietnamese: bool) -> bool {
        if !self.enabled || exe.is_empty() {
            self.general = vietnamese;
            return false;
        }
        self.programs.insert(exe.to_string(), vietnamese);
        true
    }

    /// Everything that is remembered, in the order of the names.
    pub fn list(&self) -> Vec<(String, bool)> {
        let mut all: Vec<_> = self.programs.iter().map(|(exe, v)| (exe.clone(), *v)).collect();
        all.sort();
        all
    }

    /// The user has changed the list. None: this program is like all the others again.
    pub fn set(&mut self, exe: &str, vietnamese: Option<bool>) {
        match vietnamese {
            Some(v) => self.programs.insert(exe.to_string(), v),
            None => self.programs.remove(exe),
        };
    }

    pub fn clear(&mut self) {
        self.programs.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_program_has_its_own() {
        let mut m = Modes::new(true, true, [("code.exe".to_string(), false)]);
        assert_eq!((m.wanted("code.exe"), m.wanted("brave.exe"), m.wanted("")), (Some(false), Some(true), None));
        assert!(m.switched("brave.exe", false));
        assert_eq!((m.wanted("brave.exe"), m.wanted("discord.exe")), (Some(false), Some(true)));
        assert!(!m.switched("", false), "no program: for all the others");
        assert_eq!((m.wanted("discord.exe"), m.wanted("brave.exe")), (Some(false), Some(false)));
        assert!(m.switched("brave.exe", true));
        assert_eq!(m.wanted("brave.exe"), Some(true));

        let names = |m: &Modes| m.list().into_iter().map(|p| format!("{} {}", p.0, p.1)).collect::<Vec<_>>();
        assert_eq!(names(&m), ["brave.exe true", "code.exe false"]);
        m.set("code.exe", Some(true));
        m.set("brave.exe", None);
        assert_eq!(names(&m), ["code.exe true"]);
        assert_eq!((m.wanted("code.exe"), m.wanted("brave.exe")), (Some(true), Some(false)), "like the others");
        for name in "hgfedcba".chars() {
            m.set(&name.to_string(), Some(true));
        }
        let order: String = m.list().iter().map(|p| p.0.chars().next().unwrap()).collect();
        assert_eq!(order, "abccdefgh", "in the order of the names");
        m.clear();
        assert_eq!(m.wanted("brave.exe"), Some(false));
        m.enabled = false;
        assert!(!m.switched("code.exe", true) && m.general);
        assert_eq!(m.wanted("code.exe"), None);
    }
}
