import type { ReaderTicket } from "../types";

export interface PdfViewport {
  width: number;
  height: number;
  clone: (options?: { scale?: number; rotation?: number }) => PdfViewport;
}

export interface PdfPage {
  pageNumber: number;
  getViewport: (options: { scale: number; rotation?: number }) => PdfViewport;
  render: (context: { canvasContext: CanvasRenderingContext2D; viewport: PdfViewport }) => { promise: Promise<void>; cancel: () => void };
  cleanup: () => void;
}

export interface PdfDocument {
  numPages: number;
  getPage: (pageNumber: number) => Promise<PdfPage>;
  cleanup: () => void;
  destroy: () => Promise<void>;
}

interface PdfJsModule {
  GlobalWorkerOptions: { workerSrc: string };
  getDocument: (options: { url: string; isEvalSupported: false; enableXfa: false; disableRange: false }) => { promise: Promise<PdfDocument> };
}

export async function openPdf(ticket: ReaderTicket): Promise<PdfDocument> {
  const pdfModuleUrl = new URL("/pdfjs/pdf.mjs", window.location.origin).href;
  const pdfjs = await import(/* @vite-ignore */ pdfModuleUrl) as PdfJsModule;
  pdfjs.GlobalWorkerOptions.workerSrc = new URL("/pdfjs/pdf.worker.mjs", window.location.origin).href;
  return pdfjs.getDocument({
    url: ticket.streamUrl,
    isEvalSupported: false,
    enableXfa: false,
    disableRange: false,
  }).promise;
}
