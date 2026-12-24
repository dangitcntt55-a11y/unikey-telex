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
        m.clear();
        assert_eq!(m.wanted("brave.exe"), Some(false));
        m.enabled = false;
        assert!(!m.switched("code.exe", true) && m.general);
        assert_eq!(m.wanted("code.exe"), None);
    }
}
