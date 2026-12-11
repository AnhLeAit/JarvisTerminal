//! Phân loại câu nói: lệnh Jarvis tự làm, phím / chữ gõ vào terminal, hay câu chuyển nguyên cho trợ lý AI.
//! Chỉ phân tích chữ (không I/O, không trạng thái), dùng chung cho mọi bản; phần thực thi nằm ở app.
//!
//! Nguyên tắc chống nhầm:
//! - Lệnh Jarvis chỉ nhận khi CẢ CÂU là cụm lệnh (cho phép xen từ đệm như "đi", "nhé", "giúp tôi", "please").
//!   "dừng" là lệnh, "dùng Redis đi" thì chuyển cho trợ lý.
//! - Câu NÓI chỉ được gửi cho trợ lý khi mở đầu bằng "gõ" / "type" ("gõ dùng Redis đi"). Câu nói khác không khớp lệnh nào
//!   thì bỏ qua (`Route::Unknown`), để nói chuyện bên cạnh hay nghe nhầm không bị gửi đi. Chữ gõ tay ở ô lệnh vẫn gửi thẳng.
//! - So khớp giữ chữ cái tiếng Việt (ư ơ ô â ă ê đ), chỉ bỏ dấu thanh: "dừng" ≠ "dùng" ≠ "đúng", "nhỏ" ≠ "nhớ".
//!   Câu không có dấu (bộ nhận dạng tiếng Anh) thì so khớp bỏ dấu hoàn toàn.

use super::keys::{key_command, key_sequence, send_text, split_trailing_enter, ENTER_SOUNDS};
use super::text::{fold, fold_words, sounds_like, toneless};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

// ================= So khớp cả câu =================

/// Một tập cụm từ, lưu sẵn ở hai dạng: bỏ dấu thanh (câu có dấu) và bỏ dấu hoàn toàn (câu không dấu).
#[derive(Clone, Default)]
pub struct PhraseSet {
    tone: Vec<Vec<String>>,
    flat: Vec<Vec<String>>,
}

fn split(s: String) -> Vec<String> {
    s.split(' ').filter(|x| !x.is_empty()).map(String::from).collect()
}

impl PhraseSet {
    pub fn new<S: AsRef<str>>(list: &[S]) -> PhraseSet {
        let mut p = PhraseSet::default();
        p.extend(list);
        p
    }
    pub fn extend<S: AsRef<str>>(&mut self, list: &[S]) {
        for s in list {
            let t = split(toneless(s.as_ref()));
            let f = split(fold(s.as_ref()));
            if !t.is_empty() {
                self.tone.push(t);
            }
            if !f.is_empty() {
                self.flat.push(f);
            }
        }
    }
    pub fn with(&self, other: &PhraseSet) -> PhraseSet {
        let mut p = self.clone();
        p.tone.extend(other.tone.iter().cloned());
        p.flat.extend(other.flat.iter().cloned());
        p
    }
    fn forms(&self, plain: bool) -> &[Vec<String>] {
        if plain { &self.flat } else { &self.tone }
    }
}

/// Câu nói đã chuẩn hoá.
pub struct Utterance {
    pub raw: String,
    pub tone: Vec<String>,
    pub flat: Vec<String>,
    /// Không có chữ có dấu: so khớp bằng dạng bỏ dấu hoàn toàn.
    pub plain: bool,
}

impl Utterance {
    pub fn new(s: &str) -> Utterance {
        let raw = s.trim().to_string();
        Utterance {
            tone: split(toneless(&raw)),
            flat: fold_words(&raw),
            plain: !raw.chars().any(|c| !c.is_ascii() && c.is_alphabetic()),
            raw,
        }
    }

    fn words(&self) -> &[String] {
        if self.plain { &self.flat } else { &self.tone }
    }

    pub fn is_empty(&self) -> bool {
        self.flat.is_empty()
    }

    /// Cả câu chỉ gồm các cụm trong `set` (ít nhất một cụm), xen các từ đệm (và `extra`).
    pub fn is_only(&self, set: &PhraseSet, extra: Option<&PhraseSet>) -> bool {
        let w = self.words();
        if w.is_empty() {
            return false;
        }
        let main = set.forms(self.plain);
        let mut fill: Vec<&Vec<String>> = fillers().forms(self.plain).iter().collect();
        if let Some(e) = extra {
            fill.extend(e.forms(self.plain).iter());
        }
        let at = |p: &Vec<String>, i: usize| i + p.len() <= w.len() && w[i..i + p.len()] == p[..];
        // 0: chưa tới; 1: tới được, chưa có cụm chính; 2: tới được, đã có cụm chính.
        let mut reach = vec![0u8; w.len() + 1];
        reach[0] = 1;
        for i in 0..w.len() {
            if reach[i] == 0 {
                continue;
            }
            for p in main {
                if at(p, i) {
                    reach[i + p.len()] = 2;
                }
            }
            for p in &fill {
                if at(p, i) {
                    reach[i + p.len()] = reach[i + p.len()].max(reach[i]);
                }
            }
        }
        reach[w.len()] == 2
    }
}

// ================= Ngữ cảnh và kết quả =================

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct RouteAgent {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub voice: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ctx {
    /// Câu nói (nhận dạng giọng nói). false = chữ gõ tay ở ô lệnh: câu không khớp lệnh nào thì gửi thẳng cho trợ lý.
    pub spoken: bool,
    /// Chế độ gõ: câu nói trước là "gõ / type …", nên câu nói không khớp lệnh nào cũng được gửi cho trợ lý (không cần "gõ").
    pub typing: bool,
    pub has_session: bool,
    /// Trợ lý đang hiện hộp hỏi xác nhận (menu Yes/No hoặc [y/n]).
    pub agent_asking: bool,
    /// Jarvis vừa hỏi "bạn chắc chứ?" và đang chờ có / không.
    pub confirm_pending: bool,
    /// Số thư mục đang chờ chọn ("cái thứ mấy?").
    pub dir_choices: usize,
    pub agents: Vec<RouteAgent>,
    /// Cách gọi riêng người dùng đã dạy: id lệnh -> các câu.
    pub personal: HashMap<String, Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Route {
    /// Câu rỗng.
    None,
    /// Trả lời câu hỏi xác nhận của Jarvis.
    Confirm { yes: bool },
    /// Chọn thư mục số n (1…).
    ChooseDir { index: usize },
    CancelDir,
    /// Cách gọi riêng -> id lệnh (lệnh Jarvis, phím, "open:<agent>").
    Personal { id: String },
    /// Các phím (id trong `keys::key_bytes`).
    Keys { ids: Vec<String> },
    /// Tìm thư mục theo tên.
    MoveDir { name: String },
    /// Lệnh Jarvis tự làm (id: "stop", "silence", "fullscreen"…).
    Command { id: String },
    /// Trả lời hộp hỏi của trợ lý: có / không.
    Answer { yes: bool },
    /// Mở trợ lý.
    Open { id: String },
    /// Chỉ nghe được "enter": có thể nghe lộn, bỏ qua.
    EnterMisheard,
    /// Chuyển nguyên câu cho trợ lý (kèm Enter).
    Send { text: String },
    /// Câu nói không có "gõ / type" và không khớp lệnh nào: không gửi, nhắc người dùng cách nói.
    Unknown { text: String },
}

// ================= Bảng cụm từ =================

fn fillers() -> &'static PhraseSet {
    static S: OnceLock<PhraseSet> = OnceLock::new();
    S.get_or_init(|| {
        PhraseSet::new(&[
            "đi", "nhé", "nhe", "nha", "nhá", "giúp", "giùm", "dùm", "hộ", "giúp tôi", "giùm tôi", "cho tôi", "cho mình", "hãy", "vui lòng",
            "làm ơn", "ngay", "luôn", "nào", "đó", "à", "ạ", "ơi", "một chút", "chút", "một tí", "tí", "một xíu", "xíu", "please", "now",
            "can you", "could you", "hey", "jarvis", "javis",
        ])
    })
}
const SINGLE_FILLERS: &[&str] = &["di", "nhe", "nha", "giup", "gium", "dum", "ho", "hay", "ngay", "luon", "nao", "do", "a", "oi", "please", "now", "hey", "jarvis", "javis"];

/// id lệnh Jarvis -> các cách nói. Mỗi câu chỉ khớp trọn một lệnh nên thứ tự không quan trọng.
const COMMANDS: &[(&str, &[&str])] = &[
    ("ping", &["nói gì đi", "nói gì đó đi", "nói gì đi chứ", "nói gì đi nào", "lên tiếng đi", "có đó không", "có ở đó không",
               "bạn có đó không", "còn đó không", "nghe không", "nghe tôi không", "say something", "say anything", "are you there",
               "you there", "are you listening", "can you hear me", "talk to me"]),
    ("front", &["chạy lại đây", "chạy ra đây", "chạy qua đây", "chạy về đây", "chạy đến đây", "chạy tới đây", "nổi lên", "hiện lên", "on top", "ontop", "bring to front", "come to front", "đâu rồi", "nghe này", "lại đây", "mau ra đây",
        "ra đây", "ra đây mau", "đến đây", "qua đây", "về đây", "where are you", "where r you", "come here", "come over here", "listen up", "get over here", "come out here", "i need you"]),
    ("faster", &["đọc nhanh", "đọc nhanh lên", "đọc nhanh hơn", "nói nhanh", "nói nhanh lên", "nói nhanh hơn", "nhanh lên", "nhanh hơn",
        "tăng tốc", "tăng tốc độ", "tăng tốc độ đọc", "faster", "speak faster", "read faster", "talk faster", "speed up"]),
    ("slower", &["đọc chậm", "đọc chậm lại", "đọc chậm hơn", "nói chậm", "nói chậm lại", "nói chậm hơn", "chậm lại", "chậm hơn", "giảm tốc",
        "giảm tốc độ", "giảm tốc độ đọc", "slower", "slow down", "speak slower", "read slower", "talk slower"]),
    ("unmute", &["unmute", "un mute", "bật tiếng", "bật lại tiếng", "bật âm thanh", "bật loa", "mở tiếng", "mở loa", "mở âm thanh", "bật giọng",
        "sound on", "turn sound on", "turn the sound on"]),
    ("auto-approve-on", &["bật tự duyệt", "bật tự động duyệt", "bật auto approve", "tự duyệt", "tự động duyệt", "tự động cho phép", "bật tự cho phép",
        "auto approve", "auto approve on", "turn on auto approve", "enable auto approve", "turn auto approve on"]),
    ("auto-approve-off", &["tắt tự duyệt", "tắt tự động duyệt", "tắt auto approve", "dừng tự duyệt", "hết tự duyệt", "tắt tự cho phép",
        "auto approve off", "turn off auto approve", "disable auto approve", "turn auto approve off"]),
    ("mute", &["mute", "mute đi", "tắt tiếng", "tắt âm thanh", "tắt loa", "tắt giọng", "sound off", "turn sound off", "turn the sound off"]),
    ("louder", &["nói to", "nói to lên", "nói to hơn", "đọc to", "đọc to lên", "đọc to hơn", "to lên", "to hơn", "to nữa", "to nữa lên", "nói lớn",
        "nói lớn lên", "nói lớn hơn", "tăng âm", "tăng âm lượng", "tăng âm lượng lên", "tăng tiếng", "tăng volume", "louder", "volume up",
        "speak up", "turn up", "turn it up", "turn up the volume", "increase volume", "increase the volume"]),
    ("quieter", &["nói nhỏ", "nói nhỏ lại", "nói nhỏ hơn", "đọc nhỏ", "đọc nhỏ lại", "đọc nhỏ hơn", "nhỏ lại", "nhỏ hơn", "nhỏ đi", "nhỏ nữa",
        "giảm âm", "giảm âm lượng", "giảm âm lượng xuống", "giảm tiếng", "giảm volume", "quieter", "softer", "volume down", "turn down",
        "turn it down", "turn down the volume", "decrease volume", "decrease the volume", "lower volume", "lower the volume"]),
    ("read-all", &["đọc hết", "đọc toàn bộ", "đọc đầy đủ", "đọc tất cả", "đọc cả câu", "đọc hết câu trả lời", "đọc toàn bộ câu trả lời",
        "read all", "read everything", "read it all", "read the whole thing", "read the whole answer", "read the full answer", "full answer"]),
    ("do-it", &["làm đi", "cứ làm đi", "làm theo gợi ý", "làm theo đi", "làm như gợi ý", "do it", "go for it", "go ahead", "follow the suggestion",
        "take the suggestion", "accept the suggestion"]),
    // Dừng đọc VÀ gửi Esc nếu trợ lý đang chạy.
    ("stop", &["dừng", "dừng lại", "ngừng", "ngừng lại", "dừng hết", "dừng hết lại", "stop", "stop it", "stop now"]),
    // Chỉ dừng đọc, không đụng tới trợ lý.
    ("silence", &["im", "im lặng", "im đi", "thôi", "đủ rồi", "ok rồi", "okay rồi", "oke rồi", "được rồi", "be quiet", "silence", "shut up",
        "enough", "that's enough", "stop talking", "stop reading"]),
    ("lang:vi", &["tiếng việt", "nói tiếng việt", "chuyển sang tiếng việt", "đổi sang tiếng việt", "vietnamese", "speak vietnamese",
        "switch to vietnamese"]),
    ("lang:en", &["tiếng anh", "nói tiếng anh", "chuyển sang tiếng anh", "đổi sang tiếng anh", "english", "speak english", "switch to english"]),
    ("repeat", &["đọc lại", "nhắc lại", "nói lại", "repeat", "repeat that", "read again", "read it again", "say again", "say that again"]),
    ("status", &["trạng thái", "đọc trạng thái", "tình trạng", "đọc tình trạng", "tình hình", "đọc tình hình", "tình hình thế nào",
        "tình hình sao rồi", "kết quả", "đọc kết quả", "kết quả thế nào", "kết quả sao rồi", "kết quả ra sao", "dòng cuối", "đọc dòng cuối",
        "mấy dòng cuối", "đọc mấy dòng cuối", "đọc những dòng cuối", "đọc vài dòng cuối", "thế nào rồi", "sao rồi", "ra sao rồi", "xong chưa",
        "tới đâu rồi", "đến đâu rồi", "làm tới đâu rồi", "làm đến đâu rồi", "status", "read status", "read the status", "what's the status",
        "what is the status", "how is it going", "how's it going", "how did it go", "is it done", "are you done", "result", "results",
        "the result", "read last lines", "read the last lines"]),
    ("close", &["đóng phiên", "đóng phiên làm việc", "close session", "close the session", "end session", "end the session"]),
    ("clear-line", &["xoá đi", "xoá hết", "xoá sạch", "xoá dòng", "xoá dòng lệnh", "xoá tất cả", "clear line", "clear the line", "delete all",
        "erase all", "erase it", "delete it", "clear it"]),
    ("typing-off", &["thôi gõ", "hết gõ", "dừng gõ", "ngừng gõ", "tắt gõ", "tắt chế độ gõ", "thoát chế độ gõ", "xong gõ",
                     "stop typing", "end typing", "exit typing", "typing off", "typing mode off"]),
    ("hide", &["ẩn", "ẩn đi", "ẩn mình", "trốn đi", "biến đi", "hide", "hide yourself", "go away", "minimize", "get out of sight"]),
    ("unfullscreen", &["thoát toàn màn hình", "thoát full", "thoát full screen", "thu nhỏ lại", "exit full screen", "exit fullscreen",
        "leave full screen", "restore window"]),
    ("fullscreen", &["phóng to", "phóng to lên", "phóng to ra", "phóng to màn hình", "phóng to cửa sổ", "phóng lớn", "toàn màn hình",
        "phóng to toàn màn hình", "full screen", "fullscreen", "go full screen",
        "maximize", "zoom in", "mở toàn màn hình", "bật toàn màn hình"]),
];

fn commands() -> &'static Vec<(&'static str, PhraseSet)> {
    static S: OnceLock<Vec<(&'static str, PhraseSet)>> = OnceLock::new();
    S.get_or_init(|| COMMANDS.iter().map(|(id, l)| (*id, PhraseSet::new(l))).collect())
}

/// Lệnh không khớp gần đúng: làm mất việc đang dở (dừng trợ lý, đóng phiên, xoá dòng, Tab+Enter) thì phải nói đúng.
const EXACT_ONLY: &[&str] = &["stop", "close", "clear-line", "do-it"];

/// Giống nhau giữa hai từ (đã bỏ dấu, cùng chữ cái đầu): dãy chữ cái chung dài nhất / độ dài từ dài hơn.
fn word_sim(a: &str, b: &str) -> f32 {
    let (x, y): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    // Phụ âm đầu phân biệt từ tiếng Việt ("này" ≠ "đây" ≠ "bây"): khác chữ cái đầu thì không coi là gần đúng.
    if x.is_empty() || y.is_empty() || x[0] != y[0] {
        return 0.0;
    }
    let mut prev = vec![0usize; y.len() + 1];
    for c in &x {
        let mut cur = vec![0usize; y.len() + 1];
        for (j, d) in y.iter().enumerate() {
            cur[j + 1] = if c == d { prev[j] + 1 } else { prev[j + 1].max(cur[j]) };
        }
        prev = cur;
    }
    prev[y.len()] as f32 / x.len().max(y.len()) as f32
}

/// Điểm khớp của câu nói với một cách gọi lệnh: các từ của lệnh xuất hiện đúng thứ tự trong câu, mỗi từ tính theo độ
/// giống chữ cái (dưới 0,5 coi như không khớp). Chia cho số từ của lệnh: 1,0 = đủ và đúng hết.
fn phrase_score(phrase: &[String], said: &[String]) -> f32 {
    let (n, m) = (phrase.len(), said.len());
    let mut dp = vec![vec![0f32; m + 1]; n + 1];
    for i in 1..=n {
        for j in 1..=m {
            let sim = word_sim(&phrase[i - 1], &said[j - 1]);
            let take = if sim >= 0.5 { dp[i - 1][j - 1] + sim } else { 0.0 };
            dp[i][j] = dp[i - 1][j].max(dp[i][j - 1]).max(take);
        }
    }
    dp[n][m] / n as f32
}

/// Lệnh Jarvis khớp gần đúng (≥ 80%, đúng thứ tự từ) với câu nói. Lệnh một từ phải đúng từ đó. Câu chỉ được dư
/// vài từ so với lệnh (một câu dài tình cờ có vài từ khoá thì không tính). Chọn lệnh điểm cao nhất, hoà thì lệnh dài hơn.
pub fn fuzzy_command(text: &str) -> Option<String> {
    let said = fold_words(text);
    if said.is_empty() {
        return None;
    }
    let mut best: Option<(f32, usize, &str)> = None;
    for (id, list) in COMMANDS {
        if EXACT_ONLY.contains(id) {
            continue;
        }
        for p in list.iter() {
            let words = fold_words(p);
            let n = words.len();
            if n == 0 || said.len() > n + n.max(2) {
                continue;
            }
            let need = if n == 1 { 1.0 } else { 0.8 };
            // Các từ của lệnh đứng liền nhau trong câu thì cộng chút điểm: "hãy nói phóng to" là "phóng to", không phải "nói … to".
            let together = format!(" {} ", said.join(" ")).contains(&format!(" {} ", words.join(" ")));
            let score = phrase_score(&words, &said) + if together { 0.01 } else { 0.0 };
            if score + 1e-4 >= need && best.is_none_or(|(s, l, _)| score > s + 1e-4 || ((score - s).abs() <= 1e-4 && n > l)) {
                best = Some((score, n, id));
            }
        }
    }
    best.map(|(_, _, id)| id.to_string())
}

pub fn phrases(id: &str) -> PhraseSet {
    commands().iter().find(|c| c.0 == id).map(|c| c.1.clone()).unwrap_or_default()
}

macro_rules! set {
    ($name:ident, [$($p:expr),* $(,)?]) => {
        fn $name() -> &'static PhraseSet {
            static S: OnceLock<PhraseSet> = OnceLock::new();
            S.get_or_init(|| PhraseSet::new(&[$($p),*]))
        }
    };
}

// "Claude sao rồi", "trạng thái của Kiro thế".
set!(status_extra, ["vậy", "thế", "của", "bên", "nó", "it", "of"]);
// Trả lời câu hỏi xác nhận của Jarvis.
set!(confirm_yes, ["có", "có chứ", "có đi", "chắc", "chắc chắn", "đúng", "đúng rồi", "đồng ý", "được", "ok", "okay", "oke", "ô kê", "làm đi",
    "yes", "yeah", "yep", "yup", "sure", "confirm", "do it", "go ahead"]);
set!(confirm_no, ["không", "không cần", "thôi", "huỷ", "huỷ đi", "bỏ qua", "đừng", "no", "nope", "cancel", "never mind", "don't"]);
// Trả lời hộp hỏi của trợ lý.
set!(answer_yes, ["có", "có chứ", "được", "đồng ý", "cho phép", "chấp nhận", "xác nhận", "ok", "okay", "oke", "ô kê", "yes", "yeah", "yep",
    "yup", "sure", "allow", "accept", "approve", "confirm"]);
set!(answer_no, ["không", "không cho", "không đồng ý", "không được", "từ chối", "đừng", "no", "nope", "deny", "reject", "don't"]);
set!(answer_select, ["chọn", "chọn cái này", "chọn mục này", "select", "select this", "choose this"]);
set!(dir_cancel, ["huỷ", "thôi", "không", "không cần", "giữ nguyên", "cancel", "never mind", "no"]);
// Ngắt lời lúc đang đọc ("Jarvis, …").
set!(barge_pause, ["tạm dừng", "chờ chút", "đợi chút", "đợi đã", "chờ đã", "chờ tí", "đợi tí", "pause", "wait", "hold on"]);
set!(barge_skip, ["bỏ qua", "tiếp theo", "dòng tiếp", "dòng kế", "next", "skip"]);
set!(barge_resume, ["tiếp", "tiếp tục", "đọc tiếp", "continue", "go on", "resume", "keep going"]);
set!(barge_stop_extra, ["huỷ", "tắt", "không cần", "dừng đọc", "ngừng đọc", "cancel"]);
// Không cần "Jarvis": đọc trạng thái.
set!(direct_status, ["đọc trạng thái", "đọc tình trạng", "đọc tình hình", "đọc kết quả", "đọc dòng cuối", "đọc mấy dòng cuối",
    "đọc những dòng cuối", "đọc vài dòng cuối", "read status", "read the status", "read last lines", "read the last lines"]);
// "mở Claude lên", "open Claude Code", "chạy Kiro CLI".
set!(open_extra, ["lên", "ra", "code", "cli", "giúp tôi", "cho tôi"]);

const OPEN_VERBS: &[&str] = &["mở", "mở lại", "chạy", "khởi động", "bật", "open", "start", "launch", "run"];

// ================= Phân loại =================

/// Phân loại một câu (nói sau "Jarvis", hoặc gõ ở ô lệnh).
pub fn route(raw: &str, ctx: &Ctx) -> Route {
    let text = raw.trim();
    let u = Utterance::new(text);
    if u.is_empty() {
        return Route::None;
    }
    if ctx.confirm_pending {
        if u.is_only(confirm_yes(), None) {
            return Route::Confirm { yes: true };
        }
        if u.is_only(confirm_no(), None) {
            return Route::Confirm { yes: false };
        }
    }
    if ctx.dir_choices > 0 {
        if let Some(i) = choice_number(&u).filter(|i| *i <= ctx.dir_choices) {
            return Route::ChooseDir { index: i };
        }
        if u.is_only(dir_cancel(), None) {
            return Route::CancelDir;
        }
    }
    // "gõ …" / "type …": gửi câu cho trợ lý. "gõ enter", "gõ xuống xuống" là phím; "gõ abc enter" = gửi "abc".
    if let Some(t) = send_text(text) {
        // "gõ enter gõ enter gõ enter": bỏ các chữ "gõ / type" lặp lại giữa câu khi nhận dạng chuỗi phím.
        let tw: Vec<String> = fold_words(&t).into_iter().filter(|w| w != "go" && w != "type").collect();
        // Chữ trơn (gõ ok, gõ có, gõ đồng ý…) là câu gửi cho trợ lý, không phải phím Enter / y / n.
        let wordy = ["ok", "okay", "chon", "select", "dong", "xac", "return", "co", "khong", "yes", "no", "y", "n"];
        if ctx.has_session && !tw.is_empty() && !tw.iter().any(|w| wordy.contains(&w.as_str())) {
            let mut pre = vec!["nhan".to_string()];
            pre.extend(tw.iter().cloned());
            if let Some((id, n)) = key_command(&pre) {
                return Route::Keys { ids: vec![id; n] };
            }
            if let Some(ids) = key_sequence(&pre) {
                return Route::Keys { ids };
            }
        }
        let (t, _) = split_trailing_enter(&t);
        return if t.is_empty() { Route::None } else { Route::Send { text: t } };
    }
    if let Some(id) = personal_match(&u, ctx) {
        return Route::Personal { id };
    }
    if let Some(name) = move_target(&u.flat) {
        return Route::MoveDir { name };
    }
    if ctx.agent_asking {
        if u.is_only(answer_yes(), None) {
            return Route::Answer { yes: true };
        }
        if u.is_only(answer_no(), None) {
            return Route::Answer { yes: false };
        }
        if u.is_only(answer_select(), None) {
            return Route::Keys { ids: vec!["enter".into()] };
        }
    }
    let titles: Vec<&str> = ctx.agents.iter().map(|a| a.title.as_str()).collect();
    let status_fill = PhraseSet::new(&titles).with(status_extra());
    for (id, set) in commands() {
        let extra = (*id == "status").then_some(&status_fill);
        if u.is_only(set, extra) {
            return Route::Command { id: id.to_string() };
        }
    }
    let n = u.flat.join(" ");
    if (1..=3).contains(&u.flat.len()) && (ENTER_SOUNDS.contains(&n.as_str()) || u.flat.iter().all(|w| ENTER_SOUNDS.contains(&w.as_str()))) {
        return Route::EnterMisheard;
    }
    if let Some((id, times)) = key_command(&u.flat) {
        return Route::Keys { ids: vec![id; times] };
    }
    if let Some(ids) = key_sequence(&u.flat) {
        return Route::Keys { ids };
    }
    if let Some(id) = open_target(&u, ctx) {
        return Route::Open { id };
    }
    if ctx.spoken && !ctx.typing {
        // Câu nói mở đầu bằng một lệnh rồi dính thêm chữ (phòng ồn: bộ nhận dạng nối tiếng nền vào sau lệnh,
        // vd "phóng to tên mạnh hiền"): chạy lệnh đó. Không còn sợ nhầm với câu dặn trợ lý, vì câu nói gửi trợ lý
        // phải mở đầu bằng "gõ". Đang ở chế độ gõ thì không làm vậy (câu được gửi nguyên cho trợ lý).
        let words: Vec<&str> = text.split_whitespace().collect();
        const SAFE: &[&str] = &["fullscreen", "unfullscreen", "front", "ping", "status", "read-all", "repeat", "faster", "slower",
                                "louder", "quieter", "mute", "unmute", "lang:vi", "lang:en", "silence", "hide", "typing-off"];
        for k in (1..words.len().min(7)).rev() {
            let head = words[..k].join(" ");
            let head = head.trim_end_matches(|c: char| " ,.!?:;-".contains(c));
            // Chỉ lệnh vô hại (cửa sổ, giọng đọc, đọc trạng thái, mở trợ lý: có hỏi trước) và phím di chuyển; lệnh làm
            // thay đổi phiên (dừng trợ lý, Enter, Ctrl+C, xoá dòng, đóng phiên) vẫn phải khớp trọn câu.
            const NAV: &[&str] = &["up", "down", "left", "right", "tab"];
            match route(head, &Ctx { confirm_pending: false, dir_choices: 0, ..ctx.clone() }) {
                r @ Route::Open { .. } => return r,
                Route::Command { id } | Route::Personal { id } if SAFE.contains(&id.as_str()) => return Route::Command { id },
                Route::Keys { ids } if k >= 2 && ids.iter().all(|i| NAV.contains(&i.as_str())) => return Route::Keys { ids },
                _ => {}
            }
        }
        // Gần đúng: đúng thứ tự từ và giống ≥ 80% một cách gọi lệnh (vd "phóng to tên mạnh hiền" ~ "phóng to toàn màn hình").
        if let Some(id) = fuzzy_command(text) {
            return Route::Command { id };
        }
        // Chữ rác ở ĐẦU câu (đuôi chữ "Jarvis", hoặc chữ đầu nghe nhầm: "trại lại đây" = "chạy lại đây"): bỏ 1–2 chữ đầu,
        // phần còn lại phải là trọn một lệnh vô hại.
        for skip in 1..=2.min(words.len().saturating_sub(1)) {
            let tail = words[skip..].join(" ");
            match route(&tail, &Ctx { confirm_pending: false, dir_choices: 0, ..ctx.clone() }) {
                Route::Command { id } if SAFE.contains(&id.as_str()) => return Route::Command { id },
                _ => {}
            }
        }
        Route::Unknown { text: text.to_string() }
    } else {
        Route::Send { text: text.to_string() }
    }
}

/// Lệnh nói KHÔNG cần "Jarvis" ("mở Claude", "đọc trạng thái", câu mở trợ lý đã dạy) ở cuối đoạn nghe được.
/// Bộ nhận dạng của Apple cộng dồn mọi thứ nghe được trong một phiên (tới ~50 giây), nên dò 2–6 từ cuối thay vì
/// bắt cả đoạn phải là lệnh (nếu không, chỉ cần trước đó có tiếng nói chuyện là lệnh không bao giờ khớp).
/// Trả về cụm từ khớp (chỉ cụm này được chạy).
pub fn is_direct(transcript: &str, ctx: &Ctx) -> Option<String> {
    let tokens: Vec<&str> = transcript.split_whitespace().collect();
    for k in 2..=tokens.len().min(6) {
        let tail = tokens[tokens.len() - k..].join(" ");
        let tail = tail.trim_matches(|c: char| " ,.!?:;-".contains(c));
        if direct_phrase(&Utterance::new(tail), ctx) {
            return Some(tail.to_string());
        }
    }
    None
}

fn direct_phrase(u: &Utterance, ctx: &Ctx) -> bool {
    if u.flat.len() < 2 {
        return false;
    }
    if u.is_only(direct_status(), None) {
        return true;
    }
    let exact = ctx.agents.iter().any(|a| {
        let mut list: Vec<String> = OPEN_VERBS.iter().map(|v| format!("{v} {}", a.title)).collect();
        if !fold(&a.voice).is_empty() {
            list.push(a.voice.clone());
        }
        list.extend(ctx.personal.get(&format!("open:{}", a.id)).cloned().unwrap_or_default());
        u.is_only(&PhraseSet::new(&list), None)
    });
    // Gần đúng: "mở cloud", "open kilo" (động từ mở + tên nghe lệch, cùng chữ cái đầu).
    exact || (u.flat.len() <= 3 && fuzzy_open(u, ctx).is_some())
}

/// Lệnh nói lúc Jarvis đang đọc ("Jarvis, …"): "resume" | "pause" | "skip" | "mute" | "louder" | "quieter" | "stop" | "other".
pub fn barge(text: &str) -> &'static str {
    let u = Utterance::new(text);
    if u.is_empty() || u.is_only(barge_resume(), None) {
        return "resume"; // im lặng sau "Jarvis" = đọc tiếp
    }
    if u.is_only(barge_pause(), None) {
        return "pause";
    }
    if u.is_only(barge_skip(), None) {
        return "skip";
    }
    if u.is_only(&phrases("mute"), None) {
        return "mute";
    }
    if u.is_only(&phrases("louder"), None) {
        return "louder";
    }
    if u.is_only(&phrases("quieter"), None) {
        return "quieter";
    }
    if u.is_only(&phrases("stop").with(&phrases("silence")).with(barge_stop_extra()), None) {
        return "stop";
    }
    "other"
}

/// "mở Claude", "open Kiro", câu gọi riêng của trợ lý; chưa có phiên thì chỉ nói tên cũng được.
/// Nghe lệch tên ("mở cloud" → Claude) chỉ nhận khi câu là động từ mở + tên.
pub fn open_target(u: &Utterance, ctx: &Ctx) -> Option<String> {
    let mut by_title: Vec<&RouteAgent> = ctx.agents.iter().collect();
    by_title.sort_by_key(|a| std::cmp::Reverse(a.title.chars().count()));
    for a in &by_title {
        let mut list: Vec<String> = OPEN_VERBS.iter().map(|v| format!("{v} {}", a.title)).collect();
        if !fold(&a.voice).is_empty() {
            list.push(a.voice.clone());
        }
        if !ctx.has_session {
            list.push(a.title.clone());
        }
        if u.is_only(&PhraseSet::new(&list), Some(open_extra())) {
            return Some(a.id.clone());
        }
    }
    fuzzy_open(u, ctx)
}

/// "mở cloud" -> Claude: động từ mở + tên nghe lệch một chút (cùng chữ cái đầu).
fn fuzzy_open(u: &Utterance, ctx: &Ctx) -> Option<String> {
    let w: Vec<&String> = u.flat.iter().filter(|x| !SINGLE_FILLERS.contains(&x.as_str()) && !["len", "ra", "code", "cli"].contains(&x.as_str())).collect();
    let mut verbs: Vec<Vec<String>> = OPEN_VERBS.iter().map(|v| fold_words(v)).collect();
    verbs.sort_by_key(|v| std::cmp::Reverse(v.len()));
    for v in &verbs {
        if w.len() < v.len() || w[..v.len()].iter().zip(v).any(|(a, b)| *a != b) {
            continue;
        }
        let rest = &w[v.len()..];
        if !(1..=2).contains(&rest.len()) {
            continue;
        }
        let said: String = rest.iter().map(|s| s.as_str()).collect();
        for a in &ctx.agents {
            let t = fold(&a.title).replace(' ', "");
            if t.chars().count() >= 4 && said.chars().next() == t.chars().next() && sounds_like(&said, &t, Some(3)) {
                return Some(a.id.clone());
            }
        }
    }
    None
}

/// Câu gọi riêng khớp TRỌN câu nói (cho phép từ đệm). Lệnh phím chỉ áp dụng khi có phiên.
pub fn personal_match(u: &Utterance, ctx: &Ctx) -> Option<String> {
    let mut ids: Vec<&String> = ctx.personal.keys().collect();
    ids.sort();
    for id in ids {
        if super::keys::is_key(id) && !ctx.has_session {
            continue;
        }
        if u.is_only(&PhraseSet::new(&ctx.personal[id]), None) {
            return Some(id.clone());
        }
    }
    None
}

/// "chuyển đến thư mục X", "vào thư mục X", "mở thư mục X", "go to folder X", "open folder X", "cd X" → "x".
/// Bắt buộc có chữ "thư mục / folder / directory" (hoặc "cd") để "switch to dark mode" không bị hiểu là đổi thư mục.
pub fn move_target(w: &[String]) -> Option<String> {
    let starts = |s: &[String], p: &[&str]| s.len() >= p.len() && s.iter().zip(p).all(|(a, b)| a == b);
    let mut rest: Option<&[String]> = None;
    if w.first().is_some_and(|f| f == "cd") {
        rest = Some(&w[1..]);
    } else {
        const LEAD: &[&[&str]] = &[
            &["chuyen", "den"], &["chuyen", "toi"], &["chuyen", "sang"], &["chuyen", "vao"], &["di", "den"], &["di", "toi"], &["vao"], &["mo"],
            &["move", "to"], &["go", "to"], &["go", "into"], &["change", "to"], &["switch", "to"], &["cd", "to"], &["open"],
        ];
        // "thương mục": PhoWhisper hay nghe nhầm "thư mục".
        const FOLDER: &[&[&str]] = &[&["thu", "muc"], &["thuong", "muc"], &["the", "folder"], &["the", "directory"], &["folder"], &["directory"]];
        'outer: for l in LEAD {
            if !starts(w, l) {
                continue;
            }
            let r = &w[l.len()..];
            for f in FOLDER {
                if starts(r, f) {
                    rest = Some(&r[f.len()..]);
                    break 'outer;
                }
            }
        }
    }
    let mut r = rest?;
    while r.first().is_some_and(|f| ["ten", "la", "named", "called"].contains(&f.as_str())) {
        r = &r[1..];
    }
    (1..=4).contains(&r.len()).then(|| r.join(" "))
}

/// "2", "hai", "số hai", "cái thứ hai", "the second", "number two" → 2 (1…5). Cả câu phải là số thứ tự.
pub fn choice_number(u: &Utterance) -> Option<usize> {
    const MAP: &[(&str, usize)] = &[
        ("1", 1), ("mot", 1), ("nhat", 1), ("one", 1), ("first", 1),
        ("2", 2), ("hai", 2), ("nhi", 2), ("two", 2), ("second", 2),
        ("3", 3), ("ba", 3), ("three", 3), ("third", 3),
        ("4", 4), ("bon", 4), ("tu", 4), ("four", 4), ("fourth", 4),
        ("5", 5), ("nam", 5), ("five", 5), ("fifth", 5),
    ];
    const SKIP: &[&str] = &["so", "cai", "thu", "the", "number", "option", "chon", "choose", "pick", "lay", "toi"];
    let w: Vec<&String> = u.flat.iter().filter(|x| !SKIP.contains(&x.as_str()) && !SINGLE_FILLERS.contains(&x.as_str())).collect();
    if w.len() != 1 {
        return None;
    }
    MAP.iter().find(|(k, _)| *k == w[0]).map(|(_, v)| *v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agents() -> Vec<RouteAgent> {
        vec![
            RouteAgent { id: "kiro".into(), title: "Kiro".into(), voice: "Open Kiro".into() },
            RouteAgent { id: "claude".into(), title: "Claude".into(), voice: "Open Claude".into() },
        ]
    }
    /// Chữ gõ tay ở ô lệnh.
    fn ctx() -> Ctx {
        Ctx { has_session: true, agents: agents(), ..Default::default() }
    }
    /// Câu nói.
    fn voice() -> Ctx {
        Ctx { spoken: true, ..ctx() }
    }
    fn send(t: &str) -> Route {
        Route::Send { text: t.into() }
    }
    fn cmd(id: &str) -> Route {
        Route::Command { id: id.into() }
    }
    fn keys(ids: &[&str]) -> Route {
        Route::Keys { ids: ids.iter().map(|s| s.to_string()).collect() }
    }
    #[track_caller]
    fn check(t: &str, c: &Ctx, want: Route) {
        assert_eq!(route(t, c), want, "câu: {t:?}");
    }

    /// Câu dặn trợ lý từng bị Jarvis giữ lại: gõ tay thì gửi thẳng; nói thì phải có "gõ / type" mới gửi,
    /// không có thì bỏ qua (không bao giờ bị hiểu nhầm thành lệnh Jarvis).
    #[test]
    fn agent_sentences_go_to_agent() {
        for t in [
            "dùng Redis đi", "đúng rồi", "xây dựng lại", "chạy test đúng không", "fix the mutex bug", "làm chữ nhỏ hơn", "nhớ lại lỗi hôm qua",
            "làm nút to hơn", "làm font lớn hơn", "make it faster", "speed up the build", "sửa bản dịch", "show hidden files",
            "đọc lại file config", "viết bằng tiếng Anh", "translate to vietnamese", "xoá hết log cũ", "delete all unused imports",
            "file config đâu rồi", "cho nút hiện lên", "làm modal toàn màn hình", "run git status", "show test results", "in kết quả ra file",
            "sửa trạng thái nút login", "switch to dark mode", "go to the login page and fix the button", "change to typescript",
            "chuyển sang dùng async", "translate the docs", "kiểm tra dữ liệu từ CSV", "chạy cloud function", "run cloud deploy",
            "thu nhỏ lại ảnh", "upload photo lên server", "repeat the last test", "close the modal", "hide the sidebar", "stop the server",
            "làm đi phần refactor còn lại", "không", "có", "ok", "đồng ý", "open claude code docs", "Claude ơi, dừng",
            "make the window full screen", "phóng to ảnh lên",
        ] {
            check(t, &ctx(), send(t));
            // Nói mà không có "gõ": không bao giờ lọt vào trợ lý (có thể chạy một lệnh vô hại ở đầu câu).
            assert!(!matches!(route(t, &voice()), Route::Send { .. }), "{t}");
            check(&format!("gõ {t}"), &voice(), send(t));
            check(&format!("Type {t}"), &voice(), send(t));
        }
    }

    #[test]
    fn spoken_needs_prefix() {
        let v = voice();
        check("gõ dùng Redis đi", &v, send("dùng Redis đi"));
        check("Gõ chạy test giúp tôi.", &v, send("chạy test giúp tôi"));
        check("type run the tests", &v, send("run the tests"));
        check("gõ abc enter", &v, send("abc"));
        check("gõ có", &v, send("có"));
        check("gõ ok", &v, send("ok"));
        check("gõ không", &v, send("không"));
        check("gõ", &v, Route::None);
        check("gõ xuống", &v, keys(&["down"]));
        check("gõ enter", &v, keys(&["enter"]));
        check("gõ enter gõ enter gõ enter.", &v, keys(&["enter", "enter", "enter"]));
        check("gõ xuống gõ xuống", &v, keys(&["down", "down"]));
        check("nhập abc", &v, Route::Unknown { text: "nhập abc".into() });
        check("input abc", &v, Route::Unknown { text: "input abc".into() });
        check("dùng Redis đi", &v, Route::Unknown { text: "dùng Redis đi".into() });
        // Lệnh Jarvis, phím, mở trợ lý, trả lời hộp hỏi vẫn không cần tiền tố.
        check("dừng", &v, cmd("stop"));
        check("lại đây", &v, cmd("front"));
        check("chạy lại đây", &v, cmd("front"));
        check("trại lại đây.", &v, cmd("front"));
        // Gần đúng ≥ 80%, đúng thứ tự từ.
        check("phòng tơ toàn màn hình", &v, cmd("fullscreen"));
        check("đọc trạng thai giúp", &v, cmd("status"));
        check("thoát toàn mạn hình", &v, cmd("unfullscreen"));
        check("dừng lại hộ cái", &v, Route::Unknown { text: "dừng lại hộ cái".into() });
        check("hôm nay trời đẹp quá nhỉ bạn", &v, Route::Unknown { text: "hôm nay trời đẹp quá nhỉ bạn".into() });
        check("hãy nói phóng to", &v, cmd("fullscreen"));
        check("Chạy lại đây đi.", &v, cmd("front"));
        check("come here", &v, cmd("front"));
        check("chạy Claude", &v, Route::Open { id: "claude".into() });
        check("nói gì đi", &v, cmd("ping"));
        // "Phóng to lên" / "Phóng to toàn màn hình".
        check("phóng to lên", &v, cmd("fullscreen"));
        check("Phóng to toàn màn hình.", &v, cmd("fullscreen"));
        check("phóng to cửa sổ", &v, cmd("fullscreen"));
        // Phòng ồn: PhoWhisper nghe sai phần sau (log thật: "phóng to toàn màn hình" -> "phóng to tên mạnh hiền").
        check("phóng to tên mạnh hiền", &v, cmd("fullscreen"));
        check("phòng to lên đi nhá xyz", &v, cmd("fullscreen"));
        check("mở Claude đi bạn ơi xyz abc", &v, Route::Open { id: "claude".into() });
        check("chuyển sang thương mục mirror test", &v, Route::MoveDir { name: "mirror test".into() });
        // Chế độ gõ: câu gửi nguyên cho trợ lý.
        check("phóng to cái modal", &Ctx { typing: true, ..voice() }, send("phóng to cái modal"));
        check("say something", &v, cmd("ping"));
        check("are you there", &v, cmd("ping"));
        check("dừng lại để tôi nghĩ thêm về lỗi này", &v, Route::Unknown { text: "dừng lại để tôi nghĩ thêm về lỗi này".into() });
        check("enter cái file này", &v, Route::Unknown { text: "enter cái file này".into() });
        check("phóng to", &v, cmd("fullscreen"));
        check("xuống", &v, keys(&["down"]));
        check("mở Claude", &v, Route::Open { id: "claude".into() });
        check("có", &Ctx { agent_asking: true, ..voice() }, Route::Answer { yes: true });
        // Chế độ gõ: câu sau không cần "gõ"; lệnh Jarvis, phím vẫn được ưu tiên.
        let t = Ctx { typing: true, ..voice() };
        check("dùng Redis đi", &t, send("dùng Redis đi"));
        check("dừng", &t, cmd("stop"));
        check("xuống", &t, keys(&["down"]));
        check("thôi gõ", &t, cmd("typing-off"));
        check("stop typing", &t, cmd("typing-off"));
        // Chưa có phiên: "gõ …" vẫn là câu gửi cho trợ lý (app mở trợ lý rồi gửi).
        check("gõ dùng Redis", &Ctx { has_session: false, ..voice() }, send("dùng Redis"));
    }

    #[test]
    fn jarvis_commands() {
        let c = ctx();
        for (t, id) in [
            ("dừng", "stop"), ("dừng lại đi", "stop"), ("stop", "stop"), ("dung", "stop"),
            ("im lặng", "silence"), ("được rồi", "silence"), ("ok rồi", "silence"),
            ("đọc nhanh lên", "faster"), ("nói chậm lại nhé", "slower"), ("nói to lên một chút", "louder"), ("nhỏ lại", "quieter"),
            ("nói nhỏ hơn", "quieter"), ("tắt tiếng", "mute"), ("bật tiếng", "unmute"), ("unmute", "unmute"), ("đọc hết", "read-all"),
            ("làm đi", "do-it"), ("go ahead", "do-it"), ("tiếng Việt", "lang:vi"), ("english", "lang:en"), ("đọc lại", "repeat"),
            ("trạng thái", "status"), ("Claude sao rồi", "status"), ("Kiro xong chưa", "status"), ("how is it going", "status"),
            ("what's the status", "status"), ("đóng phiên", "close"), ("xoá đi", "clear-line"), ("xóa hết", "clear-line"),
            ("ẩn đi", "hide"), ("thoát toàn màn hình", "unfullscreen"), ("thu nhỏ lại", "unfullscreen"),
            ("Jarvis đâu rồi mau ra đây", "front"), ("đâu rồi", "front"), ("nổi lên", "front"), ("lại đây", "front"),
            ("Lại đây!", "front"), ("lại đây nào", "front"), ("come here", "front"), ("Come here, please", "front"), ("on top", "front"),
            // Phóng cửa sổ app toàn màn hình.
            ("phóng to", "fullscreen"), ("Phóng to.", "fullscreen"), ("phóng to giúp tôi", "fullscreen"), ("toàn màn hình", "fullscreen"),
            ("full screen", "fullscreen"), ("Full screen!", "fullscreen"), ("fullscreen please", "fullscreen"), ("phong to", "fullscreen"),
            ("toan man hinh", "fullscreen"), ("phóng to toàn màn hình", "fullscreen"), ("go full screen", "fullscreen"),
        ] {
            check(t, &c, cmd(id));
        }
    }

    #[test]
    fn key_routes() {
        let c = ctx();
        check("xuống", &c, keys(&["down"]));
        check("lên lên", &c, keys(&["up", "up"]));
        check("nhấn enter", &c, keys(&["enter"]));
        check("xuống xuống enter", &c, send("xuống xuống enter"));
        check("nhấn xuống xuống enter", &c, keys(&["down", "down", "enter"]));
        check("xuống 3 lần", &c, keys(&["down", "down", "down"]));
        check("số hai", &c, keys(&["digit:2"]));
        check("huỷ", &c, keys(&["esc"]));
        check("enter", &c, Route::EnterMisheard);
        check("ngắt hai lần", &c, keys(&["ctrl-c", "ctrl-c"]));
        check("nhấn có", &c, keys(&["yes"]));
        check("xuống", &Ctx { has_session: false, ..ctx() }, keys(&["down"]));
        check("gõ hello world", &c, send("hello world"));
        check("gõ enter", &c, keys(&["enter"]));
        check("type hello", &c, send("hello"));

    }

    #[test]
    fn answers_and_confirm() {
        let asking = Ctx { agent_asking: true, ..ctx() };
        check("có", &asking, Route::Answer { yes: true });
        check("đồng ý", &asking, Route::Answer { yes: true });
        check("yes", &asking, Route::Answer { yes: true });
        check("không", &asking, Route::Answer { yes: false });
        check("từ chối", &asking, Route::Answer { yes: false });
        check("chọn", &asking, keys(&["enter"]));
        check("số 3", &asking, keys(&["digit:3"]));
        check("dùng Redis", &asking, send("dùng Redis"));
        let confirm = Ctx { confirm_pending: true, ..ctx() };
        check("có", &confirm, Route::Confirm { yes: true });
        check("chắc chắn", &confirm, Route::Confirm { yes: true });
        check("không", &confirm, Route::Confirm { yes: false });
        check("thôi", &confirm, Route::Confirm { yes: false });
        check("dùng Redis", &confirm, send("dùng Redis"));
    }

    #[test]
    fn open_and_folders() {
        let c = ctx();
        let open = |id: &str| Route::Open { id: id.into() };
        check("mở Claude", &c, open("claude"));
        check("open kiro", &c, open("kiro"));
        check("mở cloud", &c, open("claude"));
        check("mở Claude lên", &c, open("claude"));
        check("open claude code", &c, open("claude"));
        check("Claude", &Ctx { has_session: false, ..ctx() }, open("claude"));
        check("Claude", &c, send("Claude"));
        check("chuyển đến thư mục jarvis terminal", &c, Route::MoveDir { name: "jarvis terminal".into() });
        check("vào thư mục project", &c, Route::MoveDir { name: "project".into() });
        check("cd downloads", &c, Route::MoveDir { name: "downloads".into() });
        check("go to folder documents", &c, Route::MoveDir { name: "documents".into() });
        let dirs = Ctx { dir_choices: 3, ..ctx() };
        check("hai", &dirs, Route::ChooseDir { index: 2 });
        check("cái thứ ba", &dirs, Route::ChooseDir { index: 3 });
        check("thôi", &dirs, Route::CancelDir);
        check("dùng Redis", &dirs, send("dùng Redis"));
    }

    #[test]
    fn personal_phrases_match_whole_sentence() {
        let mut c = ctx();
        c.personal.insert("do-it".into(), vec!["triển khai".into()]);
        c.personal.insert("stop".into(), vec!["phanh lại".into()]);
        check("triển khai", &c, Route::Personal { id: "do-it".into() });
        check("phanh lại đi", &c, Route::Personal { id: "stop".into() });
        check("triển khai lên staging", &c, send("triển khai lên staging"));
    }

    #[test]
    fn direct_matches_end_of_transcript() {
        let c = ctx();
        for (t, want) in [
            ("mở Claude", Some("mở Claude")),
            ("đọc trạng thái", Some("đọc trạng thái")),
            ("open kiro", Some("open kiro")),
            // Bộ nhận dạng cộng dồn: phần nghe trước đó không làm lệnh mất tác dụng.
            ("ừ để xem nào. Mở Claude", Some("Mở Claude")),
            ("blah blah test something open Kiro.", Some("open Kiro")),
            ("start cloud", Some("start cloud")),
            ("mở kilo", Some("mở kilo")),
            ("mình đọc trạng thái rồi tính", None),
            ("claude", None),
            ("mở Claude rồi làm tiếp", None),
        ] {
            assert_eq!(is_direct(t, &c).as_deref(), want, "{t}");
        }
    }

    #[test]
    fn barge_in() {
        assert_eq!(barge(""), "resume");
        assert_eq!(barge("đọc tiếp"), "resume");
        assert_eq!(barge("tạm dừng"), "pause");
        assert_eq!(barge("bỏ qua"), "skip");
        assert_eq!(barge("dừng"), "stop");
        assert_eq!(barge("thôi"), "stop");
        assert_eq!(barge("nói to lên"), "louder");
        assert_eq!(barge("dùng Redis"), "other");
    }
}
