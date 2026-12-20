// 릴리스 빌드에서 Windows 콘솔 창을 띄우지 않는다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // GTK 가 시작되기 전, 다른 스레드가 없을 때 정한다 (Linux Wayland 세션은 XWayland 로).
    tting_task_manager_platform::prefer_x11_on_wayland();
    tting_task_manager_desktop_lib::run()
}
