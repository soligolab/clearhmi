/// <reference types="vite/client" />

/** L'identità del bundle, incisa da `vite.config.ts` a ogni build.
 *  Vedi il commento là per il perché non basta la versione del runtime. */
declare const __SWS_VERSIONE__: string;
declare const __SWS_GIT__: string;
declare const __SWS_BUILD_MS__: number;
/** The product name, from `product.env` at the repo root. */
declare const __PRODUCT_NAME__: string;
declare const __PRODUCT_DIR__: string;
