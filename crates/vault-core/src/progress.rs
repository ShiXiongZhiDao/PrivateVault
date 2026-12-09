use std::time::Instant;

use crate::{FileOutcome, TaskId, TaskState, TaskStatus, TaskType};
use vault_engine::ProgressStage;

#[derive(Debug)]
pub struct ProgressTracker {
    task_id: String,
    task_type: TaskType,
    state: TaskState,
    stage: Option<ProgressStage>,
    processed: u64,
    total: u64,
    speed: u64,
    last_time: Instant,
    last_processed: u64,
    files_total: u64,
    files_done: u64,
    current_file: Option<String>,
    outcomes: Vec<FileOutcome>,
}

impl ProgressTracker {
    pub fn new(task_id: String, task_type: TaskType, total: u64) -> Self {
        Self {
            task_id,
            task_type,
            state: TaskState::Pending,
            stage: None,
            processed: 0,
            total,
            speed: 0,
            last_time: Instant::now(),
            last_processed: 0,
            files_total: 1,
            files_done: 0,
            current_file: None,
            outcomes: Vec::new(),
        }
    }

    /// ADR-0035：批量任务的文件计数（单文件任务保持 1）。
    pub fn set_files_total(&mut self, files_total: u64) {
        self.files_total = files_total.max(1);
    }

    /// 标记开始处理某个文件：更新当前文件名，不清空已完成数。
    pub fn begin_file(&mut self, name: &str) {
        self.current_file = Some(name.to_owned());
    }

    /// 记录一个文件的处理结果并推进完成数。
    pub fn finish_file(&mut self, outcome: FileOutcome) {
        self.files_done = self.files_done.saturating_add(1);
        self.current_file = None;
        self.outcomes.push(outcome);
    }

    pub fn start(&mut self) {
        self.state = TaskState::Running;
        self.last_time = Instant::now();
    }

    pub fn cancelling(&mut self) {
        if self.state == TaskState::Running || self.state == TaskState::Pending {
            self.state = TaskState::Cancelling;
        }
    }

    pub fn update(&mut self, stage: ProgressStage, processed: u64, total: u64) {
        if total != self.total || processed < self.last_processed {
            self.speed = 0;
            self.last_time = Instant::now();
            self.last_processed = processed;
        }
        self.stage = Some(stage);
        self.processed = processed;
        self.total = total;
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_time).as_secs_f64();
        if elapsed > 0.05 && processed >= self.last_processed {
            let delta = processed - self.last_processed;
            let sample = (delta as f64 / elapsed) as u64;
            self.speed = if self.speed == 0 {
                sample
            } else {
                self.speed
                    .saturating_mul(7)
                    .saturating_add(sample.saturating_mul(3))
                    / 10
            };
            self.last_time = now;
            self.last_processed = processed;
        }
    }

    pub fn status(&self) -> TaskStatus {
        let eta = if self.speed > 0 && self.processed < self.total {
            Some((self.total - self.processed).div_ceil(self.speed))
        } else {
            None
        };
        TaskStatus {
            task_id: TaskId::new(self.task_id.clone()),
            task_type: self.task_type,
            state: self.state,
            stage: self.stage,
            processed_bytes: self.processed,
            total_bytes: self.total,
            bytes_per_second: self.speed,
            eta_seconds: eta,
            error_category: None,
            error_code: None,
            output_path: None,
            files_total: self.files_total,
            files_done: self.files_done,
            current_file: self.current_file.clone(),
            outcomes: self.outcomes.clone(),
        }
    }
}
