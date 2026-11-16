import { APP_NAME } from "../app/constants";
import type { en } from "./en";

/** Vietnamese (default language). Address the user as "bạn"; commit, push, merge, branch, worktree, test, build stay English. */
export const vi: Record<keyof typeof en, string> = {
  "app.name": APP_NAME,
  "app.startupError": "Không mở được dữ liệu của ứng dụng",
  "titlebar.search": "Tìm phiên, dự án, cài đặt…",
  "titlebar.minimize": "Thu nhỏ",
  "titlebar.maximize": "Phóng to",
  "titlebar.close": "Đóng",
  "titlebar.theme": "Giao diện",
  "titlebar.language": "Ngôn ngữ",
  "theme.system": "Theo hệ thống",
  "theme.light": "Sáng",
  "theme.dark": "Tối",
  "sidebar.label": "Thanh bên",
  "sidebar.splitView": "Xem song song",
  "sidebar.hosts": "Máy chủ",
  "sidebar.workspaces": "Workspaces",
  "sidebar.settings": "Cài đặt",
  "sidebar.collapse": "Thu gọn",
  "sidebar.expand": "Mở rộng",
  "sidebar.hiddenProjects": "Hiện {n} dự án đã ẩn",
  "main.empty": "Chọn một phiên bên trái hoặc nhấn Ctrl N để tạo mới",
  "statusbar.label": "Thanh trạng thái",
  "common.cancel": "Huỷ",
  "common.save": "Lưu",
  "common.close": "Đóng",
};
