//! Collection request messages: each recipient contributes one item (`CollectionRequestMessage<T>` upstream).
//!
//! Only one exists upstream, and its item type is a `Task`, so the sender can `await Task.WhenAll` on shutdown.

/// Asks every recipient for a task that saves its state (`SuspendingMessage`).
///
/// `SuspendingMessage : CollectionRequestMessage<Task>` — the app sends it on suspend/shutdown and awaits every
/// returned task before exiting. The port has no async runtime in this crate, so the item is a boxed
/// [`SuspendingTask`] the app layer turns into a future (or joins on its blocking pool) in P7/P9.
///
/// Each recipient adds at most one task; a recipient with nothing to save adds none, which is why the collection is
/// allowed to be empty.
#[derive(Default)]
pub struct SuspendingMessage {
    tasks: Vec<SuspendingTask>,
}

impl SuspendingMessage {
    /// Creates an empty message.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of tasks collected so far.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    /// True when no recipient contributed a task.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }
}

impl std::fmt::Debug for SuspendingMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SuspendingMessage")
            .field("tasks", &self.tasks.len())
            .finish()
    }
}

impl crate::messaging::CollectionRequestMessage for SuspendingMessage {
    type Item = SuspendingTask;

    fn add(&mut self, item: Self::Item) {
        self.tasks.push(item);
    }

    fn into_items(self) -> Vec<Self::Item> {
        self.tasks
    }
}

/// One unit of work a recipient wants completed before shutdown (`Task` upstream).
///
/// A `Box<dyn FnOnce()>` rather than a future: the work (flush progress, write recent entries, checkpoint WAL) is
/// synchronous I/O that the app runs on its blocking pool. Boxing a future here would force this crate to name an
/// async runtime it deliberately does not depend on.
pub struct SuspendingTask(Box<dyn FnOnce() + Send + 'static>);

impl SuspendingTask {
    /// Wraps a synchronous save routine.
    pub fn new(work: impl FnOnce() + Send + 'static) -> Self {
        Self(Box::new(work))
    }

    /// Runs the work. Called once, by the shutdown sequence.
    pub fn run(self) {
        (self.0)();
    }
}

impl std::fmt::Debug for SuspendingTask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SuspendingTask")
    }
}
