// The product name, from `product.env` at the repo root (plan
// docs/plans/2026-12-20-rinomina-clearhmi.md, B1). Never write it by hand: a
// future rename changes one file.
export const PRODUCT_NAME: string = __PRODUCT_NAME__;

/** The folder name on the devices (`PRODUCT_DIR`, step B3 of the rename). */
export const PRODUCT_DIR: string = __PRODUCT_DIR__;

/** The data of a panel with containers, on the host: the installer's default. */
export const HOST_DATA_DIR = `/data/user/${PRODUCT_DIR}`;

/** The quadlet templates inside an image of 2.29 or later. */
export const IMAGE_QUADLET_DIR = `/usr/share/${PRODUCT_DIR}/quadlet`;
