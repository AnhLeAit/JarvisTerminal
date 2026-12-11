//! "Bộ não" dùng chung cho mọi bản (macOS, Windows, Linux): hiểu câu lệnh, phím, đọc hiểu màn hình trợ lý,
//! danh sách lệnh. Chỉ xử lý chữ, không I/O; phần thực thi (đọc to, gửi phím, cửa sổ…) nằm ở từng app.
pub mod catalog;
pub mod keys;
pub mod router;
pub mod screen;
pub mod text;
