import { defineStore } from "pinia";
import { ref } from "vue";
import type { TaskCompletion, TaskFailure, TaskProgress, TaskStatus, TaskType } from "../types/models";

const ACTIVE_TASK_KEY = "pvault.active-task-id";

export const useTaskStore = defineStore("tasks", () => {
  const active = ref(false);
  const taskId = ref("");
  const taskType = ref<TaskType | null>(null);
  const status = ref<TaskStatus | null>(null);
  const outputPath = ref<string | null>(null);
  const failure = ref<TaskFailure | null>(null);

  function clearSavedTask() {
    sessionStorage.removeItem(ACTIVE_TASK_KEY);
  }

  function begin(type: TaskType) {
    active.value = true;
    taskId.value = "";
    taskType.value = type;
    // ADR-0035：提交后立刻给出 pending 状态，消除点击到后端首条进度之间的沉默空窗。
    status.value = {
      taskId: "",
      taskType: type,
      state: "pending",
      stage: null,
      processedBytes: 0,
      totalBytes: 0,
      bytesPerSecond: 0,
      etaSeconds: null,
      errorCategory: null,
      errorCode: null,
      outputPath: null,
      filesTotal: 1,
      filesDone: 0,
      currentFile: null,
      outcomes: [],
    };
    outputPath.value = null;
    failure.value = null;
    clearSavedTask();
  }

  function bindTask(id: string) {
    taskId.value = id;
    sessionStorage.setItem(ACTIVE_TASK_KEY, id);
  }

  function savedTaskId() {
    return sessionStorage.getItem(ACTIVE_TASK_KEY);
  }

  function restore(statusValue: TaskStatus) {
    active.value = ["pending", "running", "cancelling"].includes(statusValue.state);
    taskId.value = statusValue.taskId;
    taskType.value = statusValue.taskType;
    status.value = statusValue;
    outputPath.value = statusValue.outputPath;
    failure.value = statusValue.state === "failed" ? {
      taskId: statusValue.taskId,
      taskType: statusValue.taskType,
      errorCategory: statusValue.errorCategory || "unknown",
      errorCode: statusValue.errorCode || 0,
    } : null;
    sessionStorage.setItem(ACTIVE_TASK_KEY, statusValue.taskId);
  }

  function acceptProgress(event: TaskProgress) {
    if (!active.value || (taskId.value && event.status.taskId !== taskId.value)) return;
    taskId.value = event.status.taskId;
    taskType.value = event.status.taskType;
    status.value = event.status;
  }
  function acceptCompletion(event: TaskCompletion) {
    if (!active.value || (taskId.value && event.taskId !== taskId.value)) return;
    taskId.value = event.taskId;
    taskType.value = event.taskType;
    outputPath.value = event.outputPath;
    if (status.value) {
      status.value.state = "completed";
      status.value.stage = null;
    } else {
      status.value = {
        taskId: event.taskId,
        taskType: event.taskType,
        state: "completed",
        stage: null,
        processedBytes: 0,
        totalBytes: 0,
        bytesPerSecond: 0,
        etaSeconds: null,
        errorCategory: null,
        errorCode: null,
        outputPath: event.outputPath,
        filesTotal: 1,
        filesDone: 0,
        currentFile: null,
        outcomes: [],
      };
    }
    active.value = false;
    sessionStorage.setItem(ACTIVE_TASK_KEY, event.taskId);
  }

  function acceptFailure(event: TaskFailure) {
    if (!active.value || (taskId.value && event.taskId !== taskId.value)) return;
    taskId.value = event.taskId;
    taskType.value = event.taskType;
    failure.value = event;
    if (status.value) {
      status.value.state = "failed";
      status.value.stage = null;
      status.value.errorCategory = event.errorCategory;
      status.value.errorCode = event.errorCode;
    }
    active.value = false;
    sessionStorage.setItem(ACTIVE_TASK_KEY, event.taskId);
  }

  function reset() {
    active.value = false;
    taskId.value = "";
    taskType.value = null;
    status.value = null;
    outputPath.value = null;
    failure.value = null;
    clearSavedTask();
  }

  return {
    active, taskId, taskType, status, outputPath, failure,
    begin, bindTask, savedTaskId, restore,
    acceptProgress, acceptCompletion, acceptFailure, reset,
  };
});
