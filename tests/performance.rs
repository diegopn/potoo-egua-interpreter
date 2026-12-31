use std::alloc::{GlobalAlloc, Layout, System};
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};

use potoo_egua_interpreter::{Host, Session, parse};

struct CountingAllocator;

static ALLOCATED_BYTES: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATED_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATED_BYTES.fetch_add(size, Ordering::Relaxed);
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

struct QuietHost;

impl Host for QuietHost {
    fn write_line(&mut self, _line: &str) -> io::Result<()> {
        Ok(())
    }

    fn step_events_enabled(&self) -> bool {
        false
    }

    fn cancellation_enabled(&self) -> bool {
        false
    }
}

#[test]
fn numeric_list_writes_do_not_allocate_property_keys() {
    let source = "var itens = [0]; var i = 0; enquanto (i < 10000) { itens[0] = i; i = i + 1; }";
    let program = parse(source).unwrap().resolve().unwrap();
    let mut session = Session::default();
    ALLOCATED_BYTES.store(0, Ordering::Relaxed);
    session.execute(&program, None, &mut QuietHost).unwrap();
    let allocated = ALLOCATED_BYTES.load(Ordering::Relaxed);
    assert!(
        allocated < 950_000,
        "10,000 numeric list writes allocated {allocated} bytes"
    );

    let source = "var contador_acumulado = 0; enquanto (contador_acumulado < 10000) { contador_acumulado = contador_acumulado + 1; }";
    let program = parse(source).unwrap().resolve().unwrap();
    let mut session = Session::default();
    ALLOCATED_BYTES.store(0, Ordering::Relaxed);
    session.execute(&program, None, &mut QuietHost).unwrap();
    let allocated = ALLOCATED_BYTES.load(Ordering::Relaxed);
    assert!(
        allocated < 850_000,
        "scalar assignments allocated {allocated} bytes"
    );

    let source = "var obj = {\"veryLongPropertyName\": 1}; var i=0; enquanto (i < 10000) { obj.veryLongPropertyName = obj.veryLongPropertyName + 1; i = i + 1; }";
    let program = parse(source).unwrap().resolve().unwrap();
    let mut session = Session::default();
    ALLOCATED_BYTES.store(0, Ordering::Relaxed);
    session.execute(&program, None, &mut QuietHost).unwrap();
    let allocated = ALLOCATED_BYTES.load(Ordering::Relaxed);
    assert!(
        allocated < 1_500_000,
        "property updates allocated {allocated} bytes"
    );
}
