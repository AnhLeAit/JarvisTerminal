# JarvisTerminal

App macOS (SwiftUI, Liquid Glass) bọc `kiro-cli` / `claude` trong một terminal do lõi Rust quản lý.
Nói "Jarvis" → nói lệnh (Việt/Anh) → văn bản được dán vào CLI → vài dòng cuối của kết quả được đọc lên.
Dùng được khi lái xe: không cần gõ hay nhìn màn hình.

- `core/`: Rust (portable-pty + vt100). Chạy CLI trong PTY, dựng lại màn hình terminal, lọc khung/spinner, chỉ phát phần chữ mới.
- `Sources/Jarvis`: SwiftUI. `SFSpeechRecognizer` on-device (wake word + tiếng Anh), PhoWhisper cục bộ (tiếng Việt), `AVSpeechSynthesizer` (đọc).

## Windows và Linux
Mỗi hệ có app riêng với giao diện native, dùng chung một backend Rust:

| Thư mục | Nội dung |
|---|---|
| `core/` | PTY + giả lập terminal (Rust), dùng chung cho cả ba hệ |
| `backend/` | Hiểu lệnh, trạng thái, cài đặt (cổng từ `Brain.swift`). Linux dùng trực tiếp, Windows gọi qua C API (`backend/src/ffi.rs`) |
| `linux/` | App Linux: Rust + GTK4 + libadwaita |
| `windows/` | App Windows: C# + WinUI 3 (Windows App SDK), Win2D, nền Mica |

Cả hai bản có cùng bố cục, hiệu ứng và bộ icon với bản macOS (icon tự vẽ theo hình SF Symbols, sinh bằng `scripts/icon/gen_ui_icons.py`, vì SF Symbols không được phép dùng ngoài nền tảng Apple): quả cầu, sóng âm, nền cực quang đổi màu theo trạng thái, huy hiệu phím, terminal màu (chọn / sao chép, bấm để di con trỏ), các bảng âm lượng / lệnh / trợ lý / cà phê, cài đặt, trợ lý tuỳ chỉnh, lệnh “dừng” (gửi Esc) và “làm đi” (Tab + Enter, đọc lại gợi ý).

Khác bản macOS: **chưa có nhận dạng giọng nói** (nút mic bị tắt). Gõ lệnh như khi nói vào ô dưới terminal (vd `mở kiro`, `dừng`, `làm đi`, `xuống 2 lần`); kết quả vẫn được đọc to bằng giọng của hệ thống.

**Linux** (GTK 4.12+, libadwaita 1.5+; Ubuntu 24.04, Fedora 39 trở lên), script `scripts/linux.sh`:
```
./scripts/linux.sh deps       # cài GTK4, libadwaita, speech-dispatcher (apt / dnf / pacman / zypper)
./scripts/linux.sh            # build (nếu mã nguồn đổi) rồi mở app
./scripts/linux.sh dev        # bản debug, log in ra terminal
./scripts/linux.sh install    # cài vào ~/.local, có mục trong menu ứng dụng (gỡ: uninstall)
./scripts/linux.sh test       # test của core + backend
```
Phím: gõ như terminal bình thường; Ctrl+Shift+C / V để sao chép / dán. Giọng đọc: `spd-say`, không có thì `espeak-ng`.

**Windows** (Windows 10 1809+ / 11; cần Rust với Visual Studio Build Tools, và .NET 8 SDK), script `scripts\windows.cmd` (gọi `scripts\windows.ps1`):
```
scripts\windows.cmd            # build bản Release rồi mở app
scripts\windows.cmd dev        # bản Debug, xem lỗi trong cửa sổ dòng lệnh
scripts\windows.cmd publish    # thư mục chạy được, không cần cài: dist\windows-x64\
scripts\windows.cmd test       # test của backend
```
Thêm `-Arch arm64` cho máy Windows ARM. Script tự build `backend` (Rust) và chép `jarvis_backend.dll` cạnh file .exe. Phím: Ctrl+C sao chép khi đang chọn chữ (không chọn thì gửi ^C), Ctrl+V dán. Giọng đọc tiếng Việt cần cài gói giọng nói tiếng Việt trong Cài đặt Windows.

CI (`.github/workflows/desktop.yml`) build và test cả hai bản trên Ubuntu 24.04 và Windows. Workflow chỉ chạy khi bấm tay: GitHub → Actions → desktop → Run workflow, chọn `both`, `windows` hoặc `linux`. Bản build tải ở mục Artifacts của lần chạy (giữ 7 ngày).

## Yêu cầu
macOS 26 trở lên, Xcode, Rust (`~/.cargo/bin`).

## Build và chạy
```
./run.sh          # build nếu mã nguồn đổi, rồi mở app (mặc định)
./run.sh build    # build lõi Rust + Swift, đóng gói build/JarvisTerminal.app
./run.sh dev      # chạy trực tiếp, log in ra terminal
./run.sh test     # test của lõi Rust
./run.sh clean    # xoá build
```

## Lần đầu dùng
Lần đầu mở app hiện màn hình **Cài đặt một lần**. Bấm **Cài đặt tất cả**, app tự làm hết, không cần vào System Settings:
1. Xin quyền **Microphone** và **Speech Recognition** (bấm Cho phép khi macOS hỏi).
2. Tải nhận dạng tiếng Việt offline **PhoWhisper-medium** (VinAI, BSD-3-Clause): tải ~3 GB một lần, chuyển sang dạng int8 rồi xoá bản gốc, chỉ còn ~1 GB.
3. Tuỳ chọn: giọng đọc tự nhiên VieNeu (~1,5 GB).

Mở lại màn hình này trong Cài đặt (⚙) → *Cài đặt thành phần*. App mặc định tiếng Anh; nút VI chỉ sáng khi đã cài tiếng Việt.

## Nhận dạng giọng nói (luôn offline)
- **Tiếng Anh**: bộ nhận dạng on-device của macOS (`requiresOnDeviceRecognition = true`), không bao giờ gửi giọng nói ra ngoài.
- **Tiếng Việt**: từ khoá "Jarvis" vẫn nghe liên tục bằng bộ nhận dạng tiếng Anh on-device của macOS (nhẹ, có sẵn). Nghe thấy "Jarvis" thì app ghi âm câu lệnh đến khi bạn im ~1,2 giây, rồi gửi cho PhoWhisper chạy cục bộ (`voice/stt_server.py`, faster-whisper, 127.0.0.1:8766).
- Dữ liệu ở `~/Library/Application Support/Jarvis/stt`; xoá thư mục này để gỡ. Chạy tay: `./scripts/setup-stt.sh`.

## Cách dùng
**Mở CLI.** Nói "Jarvis, open claude" / "Jarvis, mở kiro", hoặc gõ `open claude` / `open kiro` vào ô gõ (khi chưa có phiên).
App mở một terminal, rồi gõ `claude` hoặc `kiro-cli` và Enter trong đó.

**Ra lệnh.** Nói "Jarvis, <câu lệnh>". Khi bạn im khoảng 1,7 giây, câu lệnh được dán vào CLI và nhấn Enter.
Chạm vào quả cầu để nói ngay không cần "Jarvis"; chạm lần nữa để chốt lệnh; chạm khi đang đọc để dừng.

**Nhấn ⌘ (Command) để ra lệnh.** Nhấn rồi thả riêng phím ⌘ (không kèm phím nào khác) một lần là huỷ ngay lệnh Jarvis đang xử lý (đang đọc, hàng đợi, lệnh nghe dở; phiên Claude / Kiro không bị ảnh hưởng) và bắt đầu nghe lệnh mới, không cần nói "Jarvis"; im lặng khoảng 1,7 giây là chốt lệnh, hoặc nhấn Enter để gửi lệnh ngay (Enter lúc đó không đi vào terminal). Mic đang tắt thì ⌘ bật mic rồi nghe. Nhấn 2 lần = đọc 6 dòng cuối, 3 lần = đọc 3 dòng cuối. Phím tắt có ⌘ (⌘C, ⌘V, ⌘Tab, ⌘-click…) không bị tính. Space giờ là phím cách bình thường.

**Giữ ⌘ để nói.** Giữ riêng phím ⌘ (quá 0,5 giây) là bắt đầu ghi âm, không cần nói "Jarvis". Thả ⌘ là chốt lệnh và gửi vào CLI. Đang giữ mà bấm thêm phím khác hoặc rời app thì lượt ghi âm bị huỷ. Cần bật mic.

**Gõ trực tiếp.** Terminal nhận focus sẵn (bấm vào vùng terminal để lấy lại). Gõ như terminal thường:
chữ, Enter, Backspace, Tab, Esc, mũi tên, Home/End, Ctrl+chữ cái, ⌘V để dán.
**Bấm chuột để di chuyển con trỏ** trên dòng đang soạn: bấm một lần (không kéo) vào chỗ muốn sửa, app gửi đúng số phím ←/→ để con trỏ tới đó. Ô nhập nhiều dòng (Claude) thì bấm sang dòng khác cũng được (gửi thêm ↑/↓), nhưng chỉ khi không vắt qua viền ô nhập, để không lỡ mở lịch sử lệnh. Bấm ở chỗ khác ngoài ô nhập thì không làm gì. Kéo chuột vẫn là chọn chữ để copy.

**Đọc kết quả.**
- Sau khi chuyển lệnh (hoặc "gõ enter", chọn số trên menu), Jarvis chờ CLI trả lời xong (im khoảng 2,5 giây và không còn "esc to interrupt") rồi đọc tối đa 5 dòng mới. Nhấn ⌘, nói "dừng" hoặc Esc / Ctrl+C là thôi chờ.
- Muốn nghe lại tình hình bất cứ lúc nào: nói "đọc trạng thái" (không cần "Jarvis"), hoặc "Jarvis, trạng thái / tình hình / sao rồi" (đọc 5 dòng cuối), hoặc nhấn ⌘ 2 lần (đọc 6 dòng cuối).
- Mở Claude / Kiro xong, Jarvis báo "Tôi đã mở <tên trợ lý>."
- **Tự báo khi CLI cần bạn** (bật sẵn; tắt ở Cài đặt → *Báo khi CLI hỏi xác nhận / làm xong*): Claude / Kiro hỏi quyền ("Do you want to proceed?", menu `1. Yes / 2. No`, `[y/n]`, "Allow this action?") thì phát tiếng *Ping* và đọc câu hỏi kèm các lựa chọn, kể cả khi bạn không vừa ra lệnh. Trả lời bằng "Jarvis, số 1" / "Jarvis, gõ enter". Mỗi câu hỏi chỉ báo một lần. Câu trả lời thường kết thúc bằng "Would you like…?" mà không có menu lựa chọn thì không tính.
- Việc dài quá 5 phút: Jarvis đọc tạm tình hình, rồi khi CLI xong thì phát tiếng *Hero* và báo "<tên trợ lý> đã xong" kèm 5 dòng cuối.
- Claude ở auto mode in `⎿  Allowed by auto mode` dưới mỗi công cụ tự được cho phép. Khi hỏi trạng thái ("đọc trạng thái", "sao rồi", ⌘ 2 lần, nút đọc), Jarvis đọc các dòng ngay **sau** dòng đó gần nhất (kết quả của bước vừa chạy); chính dòng "Allowed by auto mode" không bao giờ được đọc. ⌘ 3 lần vẫn đọc 3 dòng cuối (menu lựa chọn).
- "Jarvis, đọc hết / đọc toàn bộ": đọc cả câu trả lời gần nhất (tối đa 60 dòng), không chỉ 5 dòng cuối.
- "Jarvis, đọc nhanh lên / đọc chậm lại", "Jarvis, nói to lên / nói nhỏ lại" (hoặc "tăng / giảm âm lượng", "faster / slower / louder / quieter"): chỉnh tốc độ và âm lượng giọng đọc, không cần mở Cài đặt.
- **⌘** 2 lần liên tiếp = đọc 6 dòng cuối; **3 lần = đọc 3 dòng cuối** (thường là các lựa chọn; dòng đang chọn `❯` được đọc là "Đang chọn: …"). Các lần nhấn cách nhau dưới ~0,35 giây.

**Ngắt lời khi đang đọc** (bật sẵn; tắt ở Cài đặt → *Ngắt lời bằng giọng nói*). Mic vẫn mở khi app đang đọc.
Nói "Jarvis" là giọng đọc **tạm dừng ngay** để nghe lệnh trong yên lặng, rồi:

| Nói sau "Jarvis" | Tác dụng |
|---|---|
| dừng, dừng lại, ngưng, thôi, im lặng, đủ rồi, stop, enough | Dừng đọc hẳn |
| tạm dừng, chờ chút, pause, wait | Giữ tạm dừng (nói "Jarvis, tiếp" để đọc tiếp) |
| tiếp, đọc tiếp, continue, (im lặng) | Đọc tiếp |
| bỏ qua, tiếp theo, next, skip | Bỏ dòng đang đọc, đọc dòng kế |
| lệnh khác | Dừng đọc rồi chạy lệnh đó (vd "Jarvis, xuống", hoặc câu hỏi mới gửi CLI) |

**Lệnh giọng nói** (nói sau "Jarvis").

Câu nói được chia làm hai nhóm: **lệnh Jarvis tự làm**, và **câu chuyển cho trợ lý** (Claude / Kiro). Để không nhầm:
- **Khi nói, chỉ câu mở đầu bằng "gõ" / "type" mới được chuyển vào terminal cho trợ lý**: "Jarvis, gõ dùng Redis cho phần cache" → gửi "dùng Redis cho phần cache" kèm Enter. Câu nói không có tiền tố này và không khớp lệnh nào thì **không gửi** (Jarvis nhắc: "hãy nói gõ, rồi nội dung"), để tiếng nói chuyện bên cạnh hay câu nghe nhầm không lọt vào trợ lý. Chữ gõ tay ở ô lệnh vẫn gửi thẳng.
- **Chế độ gõ**: sau một câu "gõ / type …", các câu nói tiếp theo không cần "gõ" nữa mà vẫn được gửi cho trợ lý (lệnh Jarvis và tên phím vẫn được ưu tiên). Tắt bằng "thôi gõ / hết gõ / stop typing", hoặc tự tắt khi mở trợ lý khác, đổi thư mục, đóng phiên, hay 5 phút không gửi gì.
- Lệnh Jarvis chỉ nhận khi **cả câu** là lệnh (được kèm từ đệm như "đi", "nhé", "giúp tôi", "please"). "Dừng" là lệnh; "dùng Redis đi", "làm nút to hơn", "run git status", "switch to dark mode" thì chuyển nguyên cho trợ lý.
- So khớp giữ chữ ư / ơ / ô / â / ă / ê / đ, chỉ bỏ dấu thanh: "dừng" ≠ "dùng" ≠ "đúng", "nhỏ" ≠ "nhớ".
- Việc làm mất phiên thì Jarvis **hỏi trước** ("Nói có hoặc không"): đóng phiên, mở trợ lý khác khi đang có phiên, đổi thư mục khi đang có phiên, Ctrl+C lần hai liền nhau, Ctrl+D. Mic tắt thì hỏi bằng hộp thoại.
- Trợ lý đang hỏi xác nhận mà bạn nói một câu thường: Jarvis hỏi có huỷ câu hỏi đó (Esc) rồi gửi câu mới không, thay vì gõ vào menu (Enter sẽ chọn "Yes").
- Chưa có phiên mà nói "gõ <câu>": Jarvis mở trợ lý đang chọn, chờ nó sẵn sàng rồi gửi câu đó.
- Logic hiểu lệnh nằm ở **`core/src/brain/`** (Rust), dùng chung cho cả macOS, Windows và Linux: `router.rs` (phân loại câu), `keys.rs` (phím, gõ chữ), `screen.rs` (đọc hiểu màn hình trợ lý: đang bận, đang hỏi, trả lời có / không), `text.rs` (chuẩn hoá chữ, wake word), `catalog.rs` (bảng lệnh). Sửa ở đây là cả ba bản cùng đổi. Kiểm tra: `cd core && cargo test`.

| Nói | Tác dụng |
|---|---|
| open / mở + claude / kiro | Mở terminal và chạy CLI |
| lại đây, come here, nổi lên, on top, đâu rồi | Đưa cửa sổ app sang màn hình (desktop / Space) bạn đang dùng và nổi lên trên mọi cửa sổ |
| phóng to, toàn màn hình, full screen | Phóng cửa sổ app lên toàn màn hình ("thu nhỏ lại" / "thoát toàn màn hình" để thoát) |
| up / lên, down / xuống, left / trái, right / phải | Phím mũi tên |
| gõ / nhấn / bấm + enter (hoặc ok, xác nhận, đồng ý) | Enter. Phải có "gõ / nhấn / bấm" phía trước để tránh nghe lộn; "gõ enter enter" = 2 lần |
| có / đồng ý / yes, không / từ chối / no (khi trợ lý đang hỏi) | Chọn mục "Yes…" / "No…" trên menu, hoặc gõ y / n + Enter với hỏi kiểu `[y/n]`. Khi trợ lý không hỏi gì thì câu được gửi nguyên cho trợ lý |
| chọn (khi trợ lý đang hỏi) | Enter: chọn mục đang sáng |
| escape, huỷ | Esc |
| tab | Tab |
| dừng, dừng lại, ngừng, stop | Dừng đọc; trợ lý đang chạy thì gửi Esc để nó dừng |
| im lặng, thôi, được rồi, be quiet, enough | Chỉ dừng đọc |
| repeat, đọc lại | Đọc lại kết quả gần nhất |
| tiếng Việt, English | Đổi ngôn ngữ |
| đóng phiên, close session | Đóng terminal (hỏi trước) |
| gõ / type + <câu> | Gửi câu cho trợ lý kèm Enter ("gõ enter", "gõ xuống" vẫn là phím) |

Sau khi gửi một câu lệnh vào CLI, Jarvis báo ngắn "Đã gửi cho <Claude/Kiro>."
"Đọc trạng thái" / "mở Claude" (không cần "Jarvis", nhưng cả đoạn nghe được phải chỉ là câu đó) hoặc "Jarvis, trạng thái / tình hình / sao rồi / Claude xong chưa": đọc 5 dòng cuối của terminal.
"Jarvis, chuyển đến thư mục <tên> / vào thư mục <tên> / go to folder <tên> / cd <tên>" (phải có chữ "thư mục / folder", trừ "cd"): tìm thư mục (Spotlight) trong thư mục nhà, đọc tối đa 5 kết quả rồi hỏi "Bạn chọn cái thứ mấy?" — trả lời "một", "hai", "số 3"… (không cần "Jarvis"), "huỷ" để thôi. Chỉ 1 kết quả thì chuyển luôn. App đổi thư mục làm việc; đang có phiên thì hỏi trước rồi mở lại Claude / Kiro ở thư mục mới.
Đang đọc mà nói "OK rồi" hoặc "Được rồi" (không cần "Jarvis"): dừng đọc.
Khi Jarvis đang nghe lệnh hoặc đang đọc, terminal tạm bỏ focus; gõ phím bất kỳ thì focus trở lại.

Tên trợ lý và từ "Jarvis" được nhận cả khi nghe lệch một chút: "kilo" → Kiro, "cloud" → Claude, "javit"/"jervis" → Jarvis.
Để tránh mở nhầm, tên nghe lệch chỉ nhận khi câu là động từ mở + tên ("mở cloud" mở Claude, "chạy cloud function" thì gửi cho trợ lý), tên phải cùng chữ cái đầu, và wake word chỉ được lệch 1 ký tự ("David", "đã vì" không đánh thức).

### Dạy cách gọi riêng
Mở bảng **Lệnh giọng nói** (nút danh sách lệnh ở thanh dưới, cạnh nút loa), bấm vào một lệnh rồi nói cách bạn muốn gọi nó (không cần "Jarvis"; bấm lần nữa để lưu ngay).
Từ đó nói "Jarvis, <cách gọi riêng>" là chạy lệnh đó. Cách gọi riêng được ưu tiên trước các luật có sẵn, nhưng chỉ khi cả câu là cách gọi đó ("triển khai" chạy lệnh đã dạy, "triển khai lên staging" thì gửi cho trợ lý).
- Mỗi lệnh nhớ tối đa 5 cách gọi; một câu chỉ thuộc về một lệnh. Bấm ✕ trên thẻ để xoá.
- Câu bắt đầu bằng "gõ / type" không dùng được (dành cho lệnh gõ chữ). Đóng bảng khi đang dạy thì câu đang nghe bị bỏ.

Ví dụ chọn "Yes, I trust this folder": "Jarvis, xuống" rồi "Jarvis, gõ enter".

## Thư mục làm việc và tin tưởng
Nút thư mục ở thanh dưới (hiện tên thư mục hiện tại) mở hộp chọn thư mục. Sau khi chọn, app hỏi có tin tưởng không:
- **Claude**: ghi `hasTrustDialogAccepted = true` cho thư mục đó trong `~/.claude.json` (sao lưu một lần ở `~/.claude.json.jarvis.bak`), nên Claude không hỏi "trust folder".
- **Kiro**: mở bằng `kiro-cli chat --trust-workspace`, bỏ qua câu hỏi "Trust this workspace?".
- Chỉ bỏ câu hỏi tin tưởng thư mục. Câu hỏi cho phép từng công cụ vẫn giữ nguyên (không dùng `--trust-all-tools`).
- Thư mục đã tin tưởng có biểu tượng dấu tick. Bỏ tin tưởng trong Cài đặt (⚙).
- Áp dụng từ lần mở Claude/Kiro kế tiếp.

## Giọng đọc tự nhiên (VieNeu-TTS, tuỳ chọn)
Mặc định app đọc bằng giọng macOS. Muốn giọng tự nhiên hơn (Việt + Anh, miễn phí, chạy offline trên máy):
Cài đặt (⚙) → **Giọng đọc** → *VieNeu (cục bộ, tự nhiên)* → **Tải giọng VieNeu**. App tự tải công cụ `uv`, Python 3.12, thư viện `vieneu` và model (khoảng 1–1,5 GB, cần internet một lần), hiện tiến trình ngay trong Cài đặt. Cài xong app tự bật; nếu lỗi sẽ dùng giọng hệ thống.
Dữ liệu nằm ở `~/Library/Application Support/Jarvis/voice`; xoá thư mục này để gỡ. Chạy tay: `./scripts/setup-voice.sh`.

## Giao diện
- Terminal chiếm phần lớn cửa sổ: nền đen ở dark mode, nền trắng ở light mode.
- Hàng trên cùng: quả cầu kính nhỏ (đổi màu theo trạng thái), trạng thái, dòng 👂 và thanh sóng âm.
- Dòng 👂 hiện nguyên văn mọi thứ mic nghe được, để xác nhận mic hoạt động. Nó cũng hiện lỗi nhận dạng (chữ cam).
- Thanh trượt nhỏ cạnh các nút phím dưới terminal chỉnh độ trong suốt của terminal (mặc định 1 = đặc).
- Thanh dưới: mic, loa (bấm nhanh = tắt/bật tiếng; nhấn giữ hoặc chuột phải = thanh trượt dọc chỉnh âm lượng giọng đọc của app, không đổi âm lượng hệ thống), đọc kết quả, mở CLI (nút đũa phép AI ✨), VI/EN, cài đặt (ngôn ngữ, tốc độ đọc, thư mục làm việc, thử giọng).

## Xử lý sự cố mic
| Hiện tượng | Nguyên nhân thường gặp |
|---|---|
| Thanh sóng âm đứng yên khi nói | Mic không thu được tiếng: kiểm tra quyền Microphone và thiết bị đầu vào |
| Sóng âm nhảy nhưng dòng 👂 trống | Chưa cài nhận dạng cho ngôn ngữ đó: mở Cài đặt (⚙) → *Cài đặt thành phần* |
| Dòng 👂 có chữ nhưng không kích hoạt | Nghe sai từ "Jarvis": thêm cách nghe đó vào `WakeWord.phrases` (`Sources/Jarvis/Core/Language.swift`) |
| Một lệnh hay bị nghe sai | Dạy cách gọi riêng cho lệnh đó trong bảng Lệnh giọng nói |
| Mỗi lần build lại bị hỏi quyền mic | `build.sh` ký bằng chứng chỉ Apple Development nếu có (hoặc đặt `SIGN_ID=...`); ký ad-hoc thì macOS hỏi lại sau mỗi lần build |

## Hạn chế
- Ngắt lời bằng giọng: mic nghe cả tiếng loa, nên ở xe ồn hoặc loa to có thể phải nói "Jarvis" rõ hơn bình thường. Dòng đang đọc có chữ "Jarvis" thì bỏ qua wake word trong lúc đọc dòng đó (tránh tự ngắt). Nếu app hay tự ngắt, tắt *Ngắt lời bằng giọng nói* trong Cài đặt; khi đó mic tắt lúc đọc như trước, dùng ⌘ hoặc chạm quả cầu.
- Màn hình terminal cố định 110 × 50. Hỗ trợ màu 16/256/truecolor, đậm, nghiêng, gạch chân, đảo màu; màu tự điều chỉnh theo Dark/Light mode.

## Icon
`Resources/AppIcon.icon` (Icon Composer, Liquid Glass) được `build.sh` biên dịch bằng `actool` thành `Assets.car`; `Resources/AppIcon.icns` là bản dự phòng.
Vẽ lại các lớp: `swiftc scripts/icon/main.swift -o /tmp/mkicon && /tmp/mkicon /tmp/out` (xuất `background.png`, `foreground.png`, iconset).
