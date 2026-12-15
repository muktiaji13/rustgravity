#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    rustgravity_lib::linux_env::configure_linux_gui_env();
    rustgravity_lib::run()
}
