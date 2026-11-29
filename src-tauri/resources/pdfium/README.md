# pdfium

Thư mục này được đóng gói vào trình cài (`bundle.resources`) và app tìm thư viện pdfium ở `<resource_dir>/pdfium/`.
Script `scripts/fetch-pdfium.*` (S5) tải thư viện động (pdfium.dll / libpdfium.so / libpdfium.dylib) về đây trước khi build.
File nhị phân không được commit.
