// The version of UDSpace, read from the workspace Cargo.toml when the site is built: no network needed.
import cargo from '../../Cargo.toml?raw';

const section = cargo.split(/^\[/m).find((part) => part.startsWith('workspace.package]')) ?? '';
const found = /^version\s*=\s*"([^"]+)"/m.exec(section)?.[1];
if (!found) throw new Error('no version in [workspace.package] of Cargo.toml');

/** The version in `[workspace.package]` of the workspace `Cargo.toml`, such as `1.0.25`. */
export const version: string = found;
