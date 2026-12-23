/**
 * Extensions common in mod folders and projects.
 * Any other name may be a folder: they get dots too, as in `Mod v1.2` or `Char.Skin`.
 */
const FILE_EXTENSIONS = new Set(
  [
    'dds png jpg jpeg gif bmp tga webp psd mp4 wav',
    'buf ib vb vb0 vb1 vb2 fmt bin blend blend1 fbx obj',
    'hlsl hlsli glsl asm cso fx',
    'txt md log json yaml yml xml html css bak tmp',
    'zip 7z rar exe dll pdb lib lnk',
    'cpp cs js map py pyc rs ts',
  ].flatMap((group) => group.split(' ')),
);

const isServerFile = (name: string): boolean => /\.(ini|toml)$/i.test(name);

const isSkippedFolder = (name: string): boolean => name.startsWith('.') || name === 'node_modules';

/**
 * Whether the server should hear that `path` was created
 * (relative to its workspace folder, with `/`):
 * it is a file the server reads, or it may be a folder that holds some.
 * Judged by name alone, because unpacking a mod or running a build creates thousands of files.
 */
export function isWorthReporting(path: string): boolean {
  const names = path.split('/');
  const name = names.at(-1) ?? '';
  if (isServerFile(name)) return true;
  if (names.some(isSkippedFolder)) return false;

  const extension = name.includes('.') ? name.slice(name.lastIndexOf('.') + 1) : '';
  return !FILE_EXTENSIONS.has(extension.toLowerCase());
}
