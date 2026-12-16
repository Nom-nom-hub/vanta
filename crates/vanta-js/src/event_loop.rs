//! Microtasks, promises, timers, and the deterministic host-driven event loop.

use std::cell::RefCell;
use std::rc::Rc;

use vanta_dom::Document;

use crate::error::JsError;
use crate::runtime::{ErrorKind, Runtime};
use crate::value::{ObjRef, ObjectKind, PromiseData, PromiseReaction, PromiseStatus, Value};

/// A scheduled timer.
#[derive(Clone)]
pub(crate) struct TimerEntry {
    pub(crate) id: u32,
    pub(crate) due_ms: f64,
    pub(crate) callback: Value,
    pub(crate) args: Vec<Value>,
    pub(crate) cancelled: bool,
    pub(crate) interval_ms: Option<f64>,
}

/// A queued microtask.
pub(crate) enum Job {
    /// Promise reaction job.
    PromiseReaction {
        reaction: PromiseReaction,
        status: PromiseStatus,
    },
    /// Callback queued by `queueMicrotask`.
    Callback(Value),
}

impl Runtime {
    /// Schedules a timer and returns its numeric id.
    pub(crate) fn schedule_timer(
        &mut self,
        callback: Value,
        delay_ms: f64,
        args: Vec<Value>,
    ) -> u32 {
        let id = self.next_timer_id;
        self.next_timer_id = self.next_timer_id.wrapping_add(1).max(1);
        let delay = if delay_ms.is_finite() && delay_ms > 0.0 {
            delay_ms
        } else {
            0.0
        };
        let due_ms = self.now_ms + delay;
        self.timers.push(TimerEntry {
            id,
            due_ms,
            callback,
            args,
            cancelled: false,
            interval_ms: None,
        });
        id
    }

    /// Schedules a repeating timer and returns its numeric id.
    pub(crate) fn schedule_interval(
        &mut self,
        callback: Value,
        delay_ms: f64,
        args: Vec<Value>,
    ) -> u32 {
        let id = self.next_timer_id;
        self.next_timer_id = self.next_timer_id.wrapping_add(1).max(1);
        let delay = if delay_ms.is_finite() && delay_ms > 0.0 {
            delay_ms
        } else {
            0.0
        };
        let due_ms = self.now_ms + delay;
        self.timers.push(TimerEntry {
            id,
            due_ms,
            callback,
            args,
            cancelled: false,
            interval_ms: Some(delay),
        });
        id
    }

    /// Cancels a timer by id. Absent ids are a no-op.
    pub(crate) fn clear_timer(&mut self, id: u32) {
        for timer in &mut self.timers {
            if timer.id == id {
                timer.cancelled = true;
            }
        }
        self.timers.retain(|timer| !timer.cancelled);
    }

    /// Queues a microtask callback.
    pub(crate) fn enqueue_microtask_callback(&mut self, callback: Value) {
        self.microtasks.push_back(Job::Callback(callback));
    }

    /// Attaches `.then` reactions to a promise.
    pub(crate) fn promise_then(
        &mut self,
        source: Rc<RefCell<PromiseData>>,
        result: ObjRef,
        on_fulfilled: Option<Value>,
        on_rejected: Option<Value>,
    ) -> Value {
        if on_rejected.is_some() {
            source.borrow_mut().handled = true;
        }
        let reaction = PromiseReaction {
            on_fulfilled,
            on_rejected,
            result,
        };
        let status = source.borrow().status.clone();
        match status {
            PromiseStatus::Pending => {
                source.borrow_mut().reactions.push(reaction);
            }
            settled => {
                self.microtasks.push_back(Job::PromiseReaction {
                    reaction,
                    status: settled,
                });
            }
        }
        Value::Undefined
    }

    /// Settles a promise as fulfilled, if still pending.
    pub(crate) fn resolve_promise(&mut self, data: &Rc<RefCell<PromiseData>>, value: Value) {
        let reactions = {
            let mut borrow = data.borrow_mut();
            if !matches!(borrow.status, PromiseStatus::Pending) {
                return;
            }
            borrow.status = PromiseStatus::Fulfilled(value.clone());
            std::mem::take(&mut borrow.reactions)
        };
        for reaction in reactions {
            self.microtasks.push_back(Job::PromiseReaction {
                reaction,
                status: PromiseStatus::Fulfilled(value.clone()),
            });
        }
    }

    /// Settles a promise as rejected, if still pending.
    pub(crate) fn reject_promise(&mut self, data: &Rc<RefCell<PromiseData>>, reason: Value) {
        let reactions = {
            let mut borrow = data.borrow_mut();
            if !matches!(borrow.status, PromiseStatus::Pending) {
                return;
            }
            borrow.status = PromiseStatus::Rejected(reason.clone());
            std::mem::take(&mut borrow.reactions)
        };
        for reaction in reactions {
            self.microtasks.push_back(Job::PromiseReaction {
                reaction,
                status: PromiseStatus::Rejected(reason.clone()),
            });
        }
    }

    /// Resolves `result_data` with `value`, adopting a returned promise's
    /// eventual state so `.then()` chains flatten like ECMAScript promises.
    pub(crate) fn settle_with_value(
        &mut self,
        result_data: &Rc<RefCell<PromiseData>>,
        value: Value,
    ) {
        if let Value::Object(object) = &value {
            let source = {
                let borrow = object.borrow();
                match &borrow.kind {
                    ObjectKind::Promise(data) => Some(data.clone()),
                    _ => None,
                }
            };
            if let Some(source) = source {
                let status = source.borrow().status.clone();
                match status {
                    PromiseStatus::Fulfilled(value) => self.resolve_promise(result_data, value),
                    PromiseStatus::Rejected(reason) => self.reject_promise(result_data, reason),
                    PromiseStatus::Pending => {
                        let data_fulfilled = result_data.clone();
                        let on_fulfilled = self.make_native_function(
                            "promise adopt resolve",
                            1,
                            Rc::new(move |rt, _doc, _this, args| {
                                let value = args.first().cloned().unwrap_or(Value::Undefined);
                                rt.resolve_promise(&data_fulfilled, value);
                                Ok(Value::Undefined)
                            }),
                        );
                        let data_rejected = result_data.clone();
                        let on_rejected = self.make_native_function(
                            "promise adopt reject",
                            1,
                            Rc::new(move |rt, _doc, _this, args| {
                                let reason = args.first().cloned().unwrap_or(Value::Undefined);
                                rt.reject_promise(&data_rejected, reason);
                                Ok(Value::Undefined)
                            }),
                        );
                        source.borrow_mut().handled = true;
                        let (dummy, _dummy_data) = self.new_promise();
                        source.borrow_mut().reactions.push(PromiseReaction {
                            on_fulfilled: Some(on_fulfilled),
                            on_rejected: Some(on_rejected),
                            result: dummy,
                        });
                    }
                }
                return;
            }
        }
        self.resolve_promise(result_data, value);
    }

    fn run_job(&mut self, doc: &mut Document, job: Job) {
        match job {
            Job::Callback(callback) => {
                if let Err(error) = self.call_value(doc, &callback, Value::Undefined, &[]) {
                    self.report_uncaught(error);
                }
            }
            Job::PromiseReaction { reaction, status } => {
                let (handler, payload, rejected) = match status {
                    PromiseStatus::Fulfilled(value) => {
                        (reaction.on_fulfilled.clone(), value, false)
                    }
                    PromiseStatus::Rejected(reason) => (reaction.on_rejected.clone(), reason, true),
                    PromiseStatus::Pending => return,
                };
                let result_data = {
                    let borrow = reaction.result.borrow();
                    match &borrow.kind {
                        ObjectKind::Promise(data) => Some(data.clone()),
                        _ => None,
                    }
                };
                let Some(result_data) = result_data else {
                    return;
                };
                match handler {
                    Some(handler) => {
                        match self.call_value(doc, &handler, Value::Undefined, &[payload]) {
                            Ok(value) => self.settle_with_value(&result_data, value),
                            Err(error) if self.budget_exhausted => self.report_uncaught(error),
                            Err(error) => self.reject_promise(&result_data, error.value),
                        }
                    }
                    None => {
                        if rejected {
                            self.reject_promise(&result_data, payload);
                        } else {
                            self.resolve_promise(&result_data, payload);
                        }
                    }
                }
            }
        }
    }

    /// Runs all queued microtasks until the queue is empty.
    ///
    /// Errors thrown by callbacks are recorded as uncaught errors. A
    /// microtask-starvation guard stops after the configured cap and records a
    /// `RangeError`.
    pub fn run_microtasks(&mut self, doc: &mut Document) {
        self.drain_microtasks(doc);
    }

    pub(crate) fn drain_microtasks(&mut self, doc: &mut Document) {
        let mut executed = 0usize;
        while let Some(job) = self.microtasks.pop_front() {
            executed += 1;
            if executed > self.max_microtasks_per_checkpoint {
                let error = self.make_error(
                    ErrorKind::RangeError,
                    "microtask checkpoint exceeded its task limit",
                );
                self.report_uncaught(error);
                self.microtasks.clear();
                break;
            }
            self.reset_step_budget();
            self.run_job(doc, job);
            if self.budget_exhausted {
                self.microtasks.clear();
                break;
            }
        }
    }

    /// Advances virtual time by `delta_ms` and runs every timer whose due time
    /// is reached, draining microtasks after each macrotask.
    pub fn advance_time(&mut self, doc: &mut Document, delta_ms: f64) {
        let delta = if delta_ms.is_finite() && delta_ms > 0.0 {
            delta_ms
        } else {
            0.0
        };
        let target = self.now_ms + delta;
        self.drain_microtasks(doc);
        while let Some(index) = self.next_timer_index(target) {
            let due_ms = self.timers[index].due_ms;
            let timer = if self.timers[index].interval_ms.is_some() {
                self.timers[index].due_ms = f64::INFINITY;
                self.timers[index].clone()
            } else {
                self.timers.remove(index)
            };
            self.now_ms = due_ms;
            self.reset_step_budget();
            if let Err(error) = self.call_value(doc, &timer.callback, Value::Undefined, &timer.args)
            {
                let exhausted = self.budget_exhausted;
                self.report_uncaught(error);
                if exhausted {
                    break;
                }
            }
            if let Some(interval) = timer.interval_ms
                && let Some(entry) = self.timers.iter_mut().find(|entry| entry.id == timer.id)
                && !entry.cancelled
            {
                entry.due_ms = self.now_ms + interval;
            }
            self.drain_microtasks(doc);
            if self.budget_exhausted {
                break;
            }
        }
        if target > self.now_ms {
            self.now_ms = target;
        }
        self.drain_microtasks(doc);
    }

    fn next_timer_index(&self, target: f64) -> Option<usize> {
        let mut best: Option<(usize, f64, u32)> = None;
        for (index, timer) in self.timers.iter().enumerate() {
            if timer.cancelled || timer.due_ms > target {
                continue;
            }
            let candidate = (index, timer.due_ms, timer.id);
            if best.is_none_or(|(_, due, id)| {
                timer.due_ms < due || (timer.due_ms == due && timer.id < id)
            }) {
                best = Some(candidate);
            }
        }
        best.map(|(index, _, _)| index)
    }

    /// Runs microtasks and all timers, advancing virtual time to timer due
    /// times, until no work remains.
    ///
    /// # Errors
    /// Returns a `RangeError` if more than the configured maximum number of
    /// timer tasks run, which prevents an infinite timer loop from hanging.
    pub fn run_event_loop(&mut self, doc: &mut Document) -> Result<(), JsError> {
        self.drain_microtasks(doc);
        if self.budget_exhausted {
            let error = self.make_error(ErrorKind::RangeError, "execution step limit exceeded");
            self.report_uncaught(error.clone());
            return Err(error);
        }
        let mut tasks = 0usize;
        while let Some((index, due_ms)) = self
            .timers
            .iter()
            .enumerate()
            .filter(|(_, timer)| !timer.cancelled)
            .min_by(|(_, a), (_, b)| a.due_ms.total_cmp(&b.due_ms).then_with(|| a.id.cmp(&b.id)))
            .map(|(index, timer)| (index, timer.due_ms))
        {
            tasks += 1;
            if tasks > self.max_timer_tasks {
                let error =
                    self.make_error(ErrorKind::RangeError, "event loop task limit exceeded");
                self.report_uncaught(error.clone());
                return Err(error);
            }
            if due_ms > self.now_ms {
                self.now_ms = due_ms;
            }
            let timer = if self.timers[index].interval_ms.is_some() {
                // Keep repeating timers in the list while their callback runs so
                // clearInterval() can cancel them. Park them at infinity so the
                // scheduler cannot pick them again until rescheduled below.
                self.timers[index].due_ms = f64::INFINITY;
                self.timers[index].clone()
            } else {
                self.timers.remove(index)
            };
            self.reset_step_budget();
            if let Err(error) = self.call_value(doc, &timer.callback, Value::Undefined, &timer.args)
            {
                let exhausted = self.budget_exhausted;
                self.report_uncaught(error.clone());
                if exhausted {
                    return Err(error);
                }
            }
            if let Some(interval) = timer.interval_ms
                && let Some(entry) = self.timers.iter_mut().find(|entry| entry.id == timer.id)
                && !entry.cancelled
            {
                entry.due_ms = self.now_ms + interval;
            }
            self.drain_microtasks(doc);
            if self.budget_exhausted {
                let error = self.make_error(ErrorKind::RangeError, "execution step limit exceeded");
                return Err(error);
            }
        }
        Ok(())
    }

    /// Returns the number of pending (non-cancelled) timers.
    #[must_use]
    pub fn pending_timer_count(&self) -> usize {
        self.timers.iter().filter(|timer| !timer.cancelled).count()
    }
}
