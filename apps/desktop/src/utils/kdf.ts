export const DEFAULT_KDF = {
  memoryKib: 65_536,
  iterations: 3,
  parallelism: 1,
};

export function isAboveDefaultKdf(params: { memoryKib: number; iterations: number; parallelism: number }) {
  return params.memoryKib > DEFAULT_KDF.memoryKib
    || params.iterations > DEFAULT_KDF.iterations
    || params.parallelism > DEFAULT_KDF.parallelism;
}
