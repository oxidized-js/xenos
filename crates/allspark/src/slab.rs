#![allow(dead_code)]

enum Slot<T> {
    /// Occupied indices
    Occupied(T),
    /// Vacant indices
    Vacant { next_free: usize },
}

pub(crate) struct TaskSlab<T> {
    /// Pre-allocated vector
    slots: Vec<Slot<T>>,
    free_head: usize,
}

impl<T> TaskSlab<T> {
    pub(crate) fn with_capacity(cap: usize) -> Self {
        Self {
            slots: Vec::with_capacity(cap),
            free_head: usize::MAX,
        }
    }

    /// Returns the next vacant slot index without allocating if capacity exists
    pub(crate) fn next_key(&self) -> usize {
        if self.free_head != usize::MAX {
            self.free_head
        }
        else {
            self.slots
                .len()
        }
    }

    pub(crate) fn insert(&mut self, value: T) -> usize {
        if self.free_head != usize::MAX {
            let idx = self.free_head;

            match std::mem::replace(&mut self.slots[idx], Slot::Occupied(value)) {
                Slot::Vacant { next_free } => self.free_head = next_free,
                Slot::Occupied(_) => unreachable!(),
            }
            idx
        }
        else {
            let idx = self
                .slots
                .len();
            self.slots
                .push(Slot::Occupied(value));
            idx
        }
    }

    pub(crate) fn get_mut(&mut self, idx: usize) -> Option<&mut T> {
        match self
            .slots
            .get_mut(idx)
        {
            Some(Slot::Occupied(value)) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn remove(&mut self, idx: usize) {
        if idx
            < self
                .slots
                .len()
        {
            self.slots[idx] = Slot::Vacant {
                next_free: self.free_head,
            };
            self.free_head = idx;
        }
    }
}
