# Files

`silverstripe/assets` is ported to `crates/silverstripe/assets`: `File`, `Image`, `Folder`, the asset store
(`FlysystemAssetStore` with the same public and protected layout, hashed paths of protected files and the
`.protected` folder), file shortcodes and link tracking, image manipulations (`ScaleWidth`, `Fill`, `Pad`,
`CropWidth`, focus point, `Convert` between formats) and upload validation (`silverstripe/mimevalidator`).
The files, folder structure and variant names in `public/assets` are the same as PHP writes them, so the folder
can be shared.

Image resampling uses the Rust `image` crate instead of GD; variants have the same names and sizes, and pixels
close to but not identical with GD's.

`silverstripe/asset-admin` (the Files section of the CMS, uploads, the file and image insert dialogs) is ported
in `crates/silverstripe/asset-admin`.

Official counterpart: [Files](https://docs.silverstripe.org/en/6/developer_guides/files/).

Comparison scripts: `tools/assets-api-compare.sh`, `tools/assets-flow.sh`, `tools/image-compare.sh`, `tools/upload-compare.sh`.
