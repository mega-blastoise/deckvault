/**
 * The CLI's release version. Release builds inject it at compile time
 * (`--define __JOHTO_VERSION__=...` from the git tag; see build/compile.ts and
 * docker/Dockerfile.johto); source and dev builds report `dev`.
 */
declare const __JOHTO_VERSION__: string | undefined;

export const VERSION: string = typeof __JOHTO_VERSION__ === 'string' ? __JOHTO_VERSION__ : 'dev';
