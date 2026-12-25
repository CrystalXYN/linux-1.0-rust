//! panic 处理：把消息写到串口与 VGA，然后停机。

use core::panic::PanicInfo;

use crate::kprintln;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    kprintln!();
    kprintln!("*** KERNEL PANIC ***");
    kprintln!("{}", info);
    crate::halt_loop();
}
