//! Tells the user, in the window with the settings, if everything works in the program that was
//! used last. If not: why, and what to do.

/// Who typed the last word in a program.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Typist {
    Service,
    Hook,
    /// The hook, because the place has no TSF. The other places of the program may have it
    HookInOldEdit,
}

/// What is known about it.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// Empty: no program was used yet
    pub exe: String,
    /// Another keyboard program is running
    pub other: String,
    /// The program has the rights of an administrator, and UniKey does not
    pub elevated: bool,
    /// It is a game, and the user wants the game mode
    pub game: bool,
    /// The user wants the text service
    pub service: bool,
    pub installed: bool,
    /// The text service may be used in this program
    pub allowed: bool,
    /// The keyboard selected in Windows is neither the text service nor the English one
    pub foreign_keyboard: bool,
    pub game_running: bool,
    /// None: nothing was typed there
    pub typed: Option<Typist>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    Good,
    #[default]
    Info,
    Problem,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub kind: Kind,
    pub text: String,
    /// Offer the installation of the text service
    pub install: bool,
}

pub fn explain(f: &Facts) -> Status {
    let exe = &f.exe;
    let tell = |kind, text: String| Status { kind, text, install: false };
    if !f.other.is_empty() {
        return tell(
            Kind::Problem,
            format!("{} cũng đang chạy nên chữ sẽ bị nhân đôi. Hãy thoát một trong hai bộ gõ.", f.other),
        );
    }
    if exe.is_empty() {
        return tell(Kind::Info, "Gõ vài chữ trong chương trình bất kỳ rồi mở lại bảng này để xem tình trạng.".into());
    }
    if f.elevated {
        return tell(
            Kind::Problem,
            format!("{exe} chạy bằng quyền Administrator nên UniKey không nhận được phím. Hãy thoát UniKey, chuột phải vào nó rồi chọn Run as administrator."),
        );
    }
    if f.game {
        return tell(
            Kind::Info,
            format!("{exe}: chế độ game, phím để nguyên cho game. Mở khung chat là gõ được dấu. Nếu đây không phải game, vào đó bấm Ctrl+Shift+F8."),
        );
    }
    if f.service && !f.installed {
        let text = "Chưa cài TSF nên đôi khi chữ có thể bị nhân đôi. Bấm nút bên phải để cài.".into();
        return Status { kind: Kind::Problem, text, install: true };
    }
    let wanted = f.service && f.allowed;
    if wanted && f.foreign_keyboard && matches!(f.typed, None | Some(Typist::Hook)) {
        return tell(
            Kind::Problem,
            "Windows đang chọn một bàn phím khác nên TSF chưa chạy. Bấm Win+Space rồi chọn bàn phím tiếng Anh (ENG).".into(),
        );
    }
    match f.typed {
        Some(Typist::HookInOldEdit) => tell(
            Kind::Good,
            format!("{exe}: ô vừa gõ không có TSF (như ô đổi tên file), UniKey tự gõ kiểu cũ ở đó. Không cần làm gì."),
        ),
        Some(Typist::Service) => tell(Kind::Good, format!("{exe}: gõ bằng TSF, không bị double chữ.")),
        Some(Typist::Hook) if wanted && f.game_running => {
            tell(Kind::Info, format!("{exe}: tạm gõ kiểu cũ vì đang có game chạy. Thoát game là TSF tự bật lại."))
        }
        Some(Typist::Hook) if wanted => {
            tell(Kind::Problem, format!("{exe}: đang gõ kiểu cũ, chưa nhận TSF. Hãy đóng hẳn chương trình này rồi mở lại."))
        }
        Some(Typist::Hook) if !f.service => tell(Kind::Info, format!("{exe}: gõ kiểu cũ vì TSF đang tắt.")),
        Some(Typist::Hook) => tell(Kind::Info, format!("{exe}: gõ kiểu cũ vì TSF không dùng trong chương trình này.")),
        None => tell(Kind::Info, format!("{exe}: chưa gõ chữ nào ở đó.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_reason_is_the_one_that_matters() {
        let mut f = Facts { service: true, allowed: true, ..Facts::default() };
        let check = |f: &Facts, kind: Kind, part: &str| {
            let s = explain(f);
            assert!(s.kind == kind && s.text.contains(part), "{s:?}, not {part}");
            assert!(f.exe.is_empty() || s.install || s.text.contains(&f.exe) || part == "ENG" || !f.other.is_empty());
            s.install
        };
        assert!(!check(&f, Kind::Info, "bất kỳ"));
        f.exe = "a.exe".into();
        assert!(check(&f, Kind::Problem, "Chưa cài TSF"));
        f.installed = true;
        assert!(!check(&f, Kind::Info, "chưa gõ"));
        f.typed = Some(Typist::Service);
        check(&f, Kind::Good, "gõ bằng TSF");
        f.foreign_keyboard = true;
        check(&f, Kind::Good, "gõ bằng TSF"); // it was right when the user typed there
        f.typed = Some(Typist::HookInOldEdit);
        check(&f, Kind::Good, "đổi tên file"); // no other keyboard would change it
        f.typed = Some(Typist::Hook);
        check(&f, Kind::Problem, "ENG");
        f.foreign_keyboard = false;
        check(&f, Kind::Problem, "đóng hẳn");
        f.game_running = true;
        check(&f, Kind::Info, "có game chạy");
        f.allowed = false;
        check(&f, Kind::Info, "không dùng trong");
        f.foreign_keyboard = true;
        check(&f, Kind::Info, "không dùng trong");
        f.service = false;
        check(&f, Kind::Info, "TSF đang tắt");
        f.installed = false;
        assert!(!check(&f, Kind::Info, "TSF đang tắt"), "the user does not want it");
        f.game = true;
        check(&f, Kind::Info, "Ctrl+Shift+F8");
        f.elevated = true;
        check(&f, Kind::Problem, "Administrator");
        f.other = "evkey64.exe".into();
        check(&f, Kind::Problem, "evkey64.exe");
        f.exe.clear();
        check(&f, Kind::Problem, "evkey64.exe");
    }
}
