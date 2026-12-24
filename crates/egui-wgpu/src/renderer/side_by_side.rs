//! Compiling several pipelines at the same time.

/// Run three tasks and return all of their results.
///
/// Where there are threads, the second and the third task get one each. The window waits for
/// the pipelines, and a backend compiles each of them on a single thread.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn side_by_side<A, B: Send, C: Send>(
    a: impl Fn() -> A,
    b: impl Fn() -> B + Sync,
    c: impl Fn() -> C + Sync,
) -> (A, B, C) {
    std::thread::scope(|scope| {
        let thread = || std::thread::Builder::new().name("egui-wgpu pipeline".to_owned());
        let b_thread = thread().spawn_scoped(scope, &b);
        let c_thread = thread().spawn_scoped(scope, &c);
        let a = a();
        (a, finish(b_thread, &b), finish(c_thread, &c))
    })
}

#[cfg(target_arch = "wasm32")]
pub(super) fn side_by_side<A, B, C>(
    a: impl Fn() -> A,
    b: impl Fn() -> B,
    c: impl Fn() -> C,
) -> (A, B, C) {
    (a(), b(), c())
}

/// The result of a thread, or of `task` if there was no thread to be had.
#[cfg(not(target_arch = "wasm32"))]
fn finish<T>(
    thread: std::io::Result<std::thread::ScopedJoinHandle<'_, T>>,
    task: impl Fn() -> T,
) -> T {
    match thread {
        Ok(thread) => thread
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
        Err(_) => task(),
    }
}

#[cfg(test)]
mod tests {
    use super::side_by_side;

    #[test]
    fn each_result_belongs_to_its_task() {
        let text = String::from("borrowed");
        let result = side_by_side(
            || text.len(),
            || text.to_uppercase(),
            || std::thread::current().name().map(str::to_owned),
        );
        assert_eq!(result.0, 8);
        assert_eq!(result.1, "BORROWED");
        assert_eq!(result.2.as_deref(), Some("egui-wgpu pipeline"));
    }

    #[test]
    #[should_panic(expected = "driver")]
    fn a_panic_reaches_the_caller() {
        side_by_side(|| (), || panic!("driver"), || ());
    }
}
