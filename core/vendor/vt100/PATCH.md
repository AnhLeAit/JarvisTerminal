# vt100 0.16.2 (đã sửa cho JarvisTerminal)

Bản gốc: https://crates.io/crates/vt100 (MIT, xem LICENSE).

Thay đổi duy nhất: `src/grid.rs`, `Grid::scroll_up`: dòng bị cuộn khỏi màn hình được đưa vào lịch sử cuộn
khi vùng cuộn bắt đầu từ dòng đầu (`scroll_top == 0`), kể cả khi đáy vùng cuộn không phải đáy màn hình.
Bản gốc bỏ các dòng này khi có vùng cuộn riêng, nên lịch sử do Codex in ra (chèn phía trên khung nhập bằng vùng cuộn)
bị mất, cuộn lên chỉ thấy đúng một màn hình.
