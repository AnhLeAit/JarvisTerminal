//! Đọc hiểu màn hình terminal của trợ lý: dòng đáng đọc, đang bận, đang hỏi xác nhận, trả lời câu hỏi.
//! Dùng chung cho mọi bản.

use super::text::fold;
use serde::Serialize;

fn selected_label(vi: bool) -> &'static str {
    if vi { "Đang chọn:" } else { "Selected:" }
}

/// Dòng Claude in dưới mỗi công cụ được tự cho phép ở auto mode: "⎿  Allowed by auto mode".
pub fn is_auto_allowed(l: &str) -> bool {
    l.to_lowercase().contains("allowed by auto mode")
}

/// Các dòng có nội dung (bỏ khung, gợi ý phím tắt, dòng "Allowed by auto mode"); dòng đang chọn (❯) được đánh dấu.
pub fn clean_lines(text: &str, keep_auto: bool, vi: bool) -> Vec<String> {
    let deco = |c: char| "─━│┃╭╮╰╯┌┐└┘❯›>●⏺•·*|⎿".contains(c) || c.is_whitespace();
    let mut out = vec![];
    for raw in text.split('\n') {
        let l = raw.trim();
        if !l.chars().any(|c| c.is_alphanumeric()) {
            continue;
        }
        let low = l.to_lowercase();
        if low.contains("esc to interrupt") || low.contains("ctrl+") {
            continue;
        }
        if !keep_auto && is_auto_allowed(l) {
            continue;
        }
        let body = l.trim_matches(deco);
        let selected = l.starts_with('❯') || l.starts_with('›') || (l.starts_with("> ") && !l.starts_with("> /"));
        out.push(if selected { format!("{} {body}", selected_label(vi)) } else { body.to_string() });
    }
    out
}

/// n dòng cuối có nội dung.
pub fn screen_tail(screen: &str, n: usize, vi: bool) -> String {
    let l = clean_lines(screen, false, vi);
    l[l.len().saturating_sub(n)..].join("\n")
}

/// Tình hình để đọc khi hỏi trạng thái: có dòng "⎿ Allowed by auto mode" (Claude) thì đọc các dòng ngay sau dòng gần nhất
/// (kết quả của công cụ vừa chạy); không thì n dòng cuối.
pub fn status_tail(screen: &str, n: usize, vi: bool) -> String {
    if let Some(msg) = agent_message(screen, vi) {
        return msg.into_iter().take(n.max(8)).collect::<Vec<_>>().join("\n");
    }
    let lines = clean_lines(screen, true, vi);
    if let Some(i) = lines.iter().rposition(|l| is_auto_allowed(l)) {
        let after: Vec<&String> = lines[i + 1..].iter().filter(|l| !is_auto_allowed(l)).collect();
        if !after.is_empty() {
            return after.into_iter().take(n).cloned().collect::<Vec<_>>().join("\n");
        }
    }
    let f: Vec<&String> = lines.iter().filter(|l| !is_auto_allowed(l)).collect();
    f[f.len().saturating_sub(n)..].iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n")
}

/// Dòng tóm tắt việc trợ lý vừa làm ("Searched for 1 pattern, read 2 files, ran 3 shell commands", "Cogitated for 11s"…):
/// không phải lời trợ lý nói, không đọc.
fn is_activity(l: &str) -> bool {
    let low = l.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    ["searched for", "read ", "ran ", "cogitated", "thought for", "worked for", "baked for", "listed ", "found ", "edited ",
     "wrote ", "updated ", "created "]
        .iter()
        .any(|p| low.starts_with(p))
        && (low.contains(" file") || low.contains(" pattern") || low.contains(" command") || low.contains(" for ")
            || low.contains(" line") || low.contains(" director"))
}

/// Dòng gọi công cụ của Claude Code: "● Bash(cargo test)", "⏺ Read(src/main.rs)", "● Update(…)".
fn is_tool_call(body: &str) -> bool {
    let name: String = body.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':' || *c == '-').collect();
    !name.is_empty() && body[name.len()..].starts_with('(')
}

/// Câu trả lời mới nhất của trợ lý (Claude Code đánh dấu bằng ● / ⏺): từ dòng đó tới trước ô nhập lệnh (❯) ở dưới cùng,
/// bỏ dòng tóm tắt công cụ. None nếu màn hình không có dấu này (vd Kiro, shell).
pub fn agent_message(screen: &str, vi: bool) -> Option<Vec<String>> {
    let raw: Vec<&str> = screen.split('\n').collect();
    let start = raw.iter().rposition(|l| {
        let t = l.trim_start();
        (t.starts_with('●') || t.starts_with('⏺')) && !is_tool_call(t.trim_start_matches(['●', '⏺', ' ']))
    })?;
    // Ô nhập lệnh ở dưới cùng (dòng "❯" sau câu trả lời) và mọi thứ bên dưới nó không thuộc câu trả lời.
    // Câu trả lời dừng ở: ô nhập (dòng "❯", kể cả trong khung "│ ❯"; viền "╭"), hoặc dấu ● / ⏺ tiếp theo (lời gọi công cụ).
    let end = raw[start + 1..]
        .iter()
        .position(|l| {
            let t = l.trim_start();
            t.trim_start_matches(['│', '┃', ' ']).starts_with('❯') || t.starts_with('╭') || t.starts_with('●') || t.starts_with('⏺')
        })
        .map_or(raw.len(), |i| start + 1 + i);
    let block = raw[start..end].join("\n");
    let out: Vec<String> = clean_lines(&block, false, vi).into_iter().filter(|l| !is_activity(l)).collect();
    if out.is_empty() { None } else { Some(out) }
}

/// Trợ lý còn đang xử lý: Claude / Kiro hiện "esc to interrupt" / "esc to cancel" khi đang chạy.
/// Chỉ xét phần cuối màn hình: dòng trạng thái cũ còn sót trong lịch sử cuộn không tính.
pub fn cli_busy(screen: &str) -> bool {
    let lines: Vec<&str> = screen.split('\n').collect();
    let low = lines[lines.len().saturating_sub(15)..].join("\n").to_lowercase();
    low.contains("esc to interrupt") || low.contains("esc to cancel") || low.contains("esc to stop")
}

const INLINE: &[&str] = &["allow this action", "[y/n", "(y/n", "y/n/t", "[yes/no", "(yes/no"];

/// Câu hỏi trợ lý đang chờ trả lời (quyền chạy công cụ, sửa file, y/n…): câu hỏi + các lựa chọn. None nếu không hỏi gì.
/// Chỉ xét phần cuối màn hình: hộp hỏi của Claude / Kiro luôn nằm ở dưới cùng.
pub fn cli_question(screen: &str, vi: bool) -> Option<String> {
    let all = clean_lines(screen, false, vi);
    let lines = &all[all.len().saturating_sub(12)..];
    // Hỏi kiểu menu chỉ tính khi bên dưới có lựa chọn ("1. Yes", dòng đang chọn ❯), để câu trả lời thường
    // kết thúc bằng "Would you like…?" không bị hiểu là hộp hỏi quyền.
    let menu = ["do you want", "would you like", "trust this", "proceed?"];
    let i = lines.iter().rposition(|l| {
        let low = l.to_lowercase();
        INLINE.iter().any(|p| low.contains(p)) || menu.iter().any(|p| low.contains(p))
    })?;
    let is_inline = INLINE.iter().any(|p| lines[i].to_lowercase().contains(p));
    let has_options = lines[i + 1..].iter().any(|l| l.starts_with(selected_label(vi)) || option_digit(l).is_some());
    if !(is_inline || has_options) {
        return None;
    }
    let tail: Vec<&String> = lines[i..]
        .iter()
        .take(6)
        .filter(|l| {
            let low = l.to_lowercase();
            !(low.contains("esc to") || low.contains("tab to") || low.contains("enter to") || low.contains("to navigate"))
        })
        .collect();
    Some(tail.into_iter().cloned().collect::<Vec<_>>().join("\n"))
}

/// "1. Yes" / "Đang chọn: 2. Yes, allow…" -> (2, "Yes, allow…").
fn option_digit(l: &str) -> Option<(u32, &str)> {
    let l = l.strip_prefix("Đang chọn: ").or_else(|| l.strip_prefix("Selected: ")).unwrap_or(l);
    let mut c = l.chars();
    let d = c.next()?.to_digit(10)?;
    let rest = c.as_str().strip_prefix(". ").or_else(|| c.as_str().strip_prefix('.'))?;
    Some((d, rest.trim()))
}

/// Cách trả lời "có" / "không" cho câu hỏi đang hiện.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Answer {
    /// Gõ chữ rồi Enter (hỏi kiểu `[y/n]`).
    Text { text: String },
    /// Nhấn phím (id trong `keys::key_bytes`): số của mục "Yes…" / "No…", hoặc Esc / Enter.
    Key { id: String },
}

/// [y/n] thì gõ y / n; menu thì chọn đúng mục bắt đầu bằng "Yes / Allow…" hoặc "No / Deny…";
/// không tìm thấy thì "có" = mục đầu tiên, "không" = Esc.
pub fn answer(question: &str, yes: bool) -> Answer {
    let lines: Vec<&str> = question.split('\n').collect();
    if lines.first().is_some_and(|h| {
        let h = h.to_lowercase();
        INLINE.iter().any(|p| h.contains(p))
    }) {
        return Answer::Text { text: if yes { "y" } else { "n" }.into() };
    }
    let options: Vec<(u32, String)> = lines
        .iter()
        .skip(1)
        .filter_map(|l| option_digit(l))
        .map(|(d, t)| (d, fold(t).split(' ').next().unwrap_or("").to_string()))
        .collect();
    let yes_words = ["yes", "allow", "approve", "accept", "trust", "proceed", "co", "dong"];
    let no_words = ["no", "deny", "reject", "cancel", "khong", "exit", "quit"];
    let want: &[&str] = if yes { &yes_words } else { &no_words };
    if let Some((d, _)) = options.iter().find(|(_, w)| want.contains(&w.as_str())) {
        return Answer::Key { id: format!("digit:{d}") };
    }
    Answer::Key {
        id: match (yes, options.first()) {
            (true, Some((d, _))) => format!("digit:{d}"),
            (true, None) => "enter".into(),
            (false, _) => "esc".into(),
        },
    }
}

/// Dòng viền của ô nhập ("╭────╮", "────────").
pub fn is_border(l: &str) -> bool {
    let t = l.trim();
    t.contains('─') && t.chars().all(|c| "─━╭╮╰╯┌┐└┘".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE_ASK: &str = "Bash command\n  rm -rf build\nDo you want to proceed?\n❯ 1. Yes\n  2. Yes, and don't ask again for rm commands\n  3. No, and tell Claude what to do differently (esc)\n";

    #[test]
    fn question_and_answers() {
        let q = cli_question(CLAUDE_ASK, true).expect("hỏi");
        assert!(q.starts_with("Do you want to proceed?"), "{q}");
        assert_eq!(answer(&q, true), Answer::Key { id: "digit:1".into() });
        assert_eq!(answer(&q, false), Answer::Key { id: "digit:3".into() });
        let kiro = "Allow this action? Use 't' to trust (always allow) this tool for the session. [y/n/t]:";
        let q = cli_question(kiro, false).expect("hỏi");
        assert_eq!(answer(&q, true), Answer::Text { text: "y".into() });
        assert_eq!(answer(&q, false), Answer::Text { text: "n".into() });
        // Câu trả lời thường kết thúc bằng câu hỏi, không có menu: không phải hộp hỏi.
        assert_eq!(cli_question("Done. Would you like me to add tests?", false), None);
    }

    #[test]
    fn busy_only_looks_at_bottom() {
        let mut s = String::from("✻ Working… (esc to interrupt)\n");
        assert!(cli_busy(&s));
        for i in 0..30 {
            s.push_str(&format!("line {i}\n"));
        }
        assert!(!cli_busy(&s));
    }

    #[test]
    fn tails() {
        let s = "● Bash(ls)\n  ⎿  Allowed by auto mode\n  ⎿  a.txt\n     b.txt\n> \n";
        assert_eq!(status_tail(s, 5, false), "a.txt\nb.txt");
        assert!(is_border("╭────╮"));
    }

    #[test]
    fn status_reads_latest_agent_message() {
        let screen = "✻ Cogitated for 11s · done 8:10 AM\n\n\
❯ mấy từ khoá ra vít mệt quá hay là bạn cứ chủ động lắng nghe thấy lạnh thì làm luôn.\n\n\
  Searched for 1 pattern, read 2 files, ran 3 shell commands\n\n\
● Mình đang đọc phần nghe lệnh (SpeechListener, Brain.directCommand) để thêm chế độ \"luôn nghe\": không cần nói\n\
  \"Jarvis\" nữa, nghe thấy lệnh là chạy luôn.\n\n\
  Searched for 2 patterns, ran 3 shell commands\n\n\
● Bash(cargo test)\n\
  ⎿  test result: ok\n\
╭──────────────────────────╮\n\
│ ❯                        │\n\
╰──────────────────────────╯\n\
  ? for shortcuts";
        let t = status_tail(screen, 5, true);
        assert!(t.starts_with("Mình đang đọc phần nghe lệnh"), "{t}");
        assert!(t.contains("nghe thấy lệnh là chạy luôn"), "{t}");
        assert!(!t.contains("Searched") && !t.contains("mấy từ khoá") && !t.contains("shortcuts"), "{t}");
    }
}
