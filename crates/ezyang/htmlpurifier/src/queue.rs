//! `HTMLPurifier_Queue`: a simple array-backed queue, based off of the classic Okasaki persistent
//! amortized queue. The basic idea is to maintain two stacks: an input stack and an output stack.
//! When the output stack runs out, reverse the input stack and use it as the output stack.

/// `HTMLPurifier_Queue`
#[derive(Clone, Debug, Default)]
pub struct Queue<T> {
    input: Vec<T>,
    output: Vec<T>,
}

impl<T> Queue<T> {
    /// `new HTMLPurifier_Queue($input)`
    pub fn new(input: Vec<T>) -> Self {
        Queue { input, output: Vec::new() }
    }
    /// Shifts an element off the front of the queue.
    pub fn shift(&mut self) -> Option<T> {
        if self.output.is_empty() {
            self.output = std::mem::take(&mut self.input);
            self.output.reverse();
        }
        self.output.pop()
    }
    /// Pushes an element onto the front of the queue.
    pub fn push(&mut self, x: T) {
        self.input.push(x);
    }
    /// Checks if it's empty.
    pub fn is_empty(&self) -> bool {
        self.input.is_empty() && self.output.is_empty()
    }
}
