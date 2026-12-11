// Checks the rules of the repository that a machine can check. Run by `mise run rules`.
//
// 1. UDSpace is described on its own terms: no file and no commit message names another window
//    manager. The names are kept as SHA-256 hashes so that this file does not name them either.
// 2. No private network address.
// 3. No email address outside the allowed list.
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const root = process.argv[2];
const git = (...args) => execFileSync('git', ['-C', root, ...args], { encoding: 'utf8', maxBuffer: 1 << 28 });

// To add a name: printf '%s' "<name in lowercase>" | shasum -a 256
const NAMES = new Set([
  '14fe1bb23b6f61a53ae51477ce1c895b92e181496f3f976945f58477d53d0a21',
  '5e5519636f675508b5608132795a4bd48ff81ccf893841299d1bb212652de4e5',
  '88670bf6f7563a74404a67a9f22b0c09d6fe5e458e0a7568aa6efa73baf8825e',
  '9a83c6cb1126d93de4a30715b28f1f4b26b983c57fb39e6d826d7e893ae4ee74',
  '16193cd45210406c914d7b21bc2b20e464d92560ccdfe4c1b2d585d0097719ea',
  '345c74edfb0ce0820409176d0cbc2c44eac1e5e4c7382ee7e7c38d611d9ba767',
  'd4f1e9266df21a515b65eeb24af4915ba70e49ce29538bc01fa50eaf20392345',
  'b9ef8ac5b89b3136a2786cbcc6fc6c39ee35655fecc356a6420b31e0386bd9ef',
  '1d74af23dc983987d439b0b30dd402ae2b9d0308fa1db47e1170a88cd4b4526b',
  'f835b3806fddf756efe152a7634983f3d36473f44ef6931b66ab0857af93a9c4',
  '7eb9000b8d38b81b3a412b776e903eacb1eb3c4e03442f8b77209bd4cdc0e8ba',
  '3ffd62358f173a22acf8c74cede9d4b62bca90a1ff05a8cc6c9ed93e0560d127',
  '6483c838e52d68d9599a7d5da74e64dfac8f5d87b2fa0404a20aaa20210021e0',
  '52331534b91eecbd4281cf11b18e31ce6e2aeb7a0df5eba84d538ea00044ee46',
  '303d53918f641d0f1031579865beb8830eeb58bcb85c1162f9f6d6b8d966b570',
  '069d166a6b791b027e8b55f3d7c85bc755d4873c7ce8638fc5e9d6fbcea93918',
  '97edfa53070be563eb53f1a3999de8c2528641cd5c358bc5fdbe2a78735c189d',
  '902abd1da5364434632453bbde66b1edd915ce3894f51a1019007ef98370a0f9',
  '802262b4145229c0e608381498847f8f447bcf4cdb1d10202116875c0f038834',
  '23042cdc55bb4be0c390e2c0ee3b309b4ca12d49839b4b7682ff7c3d6ca108d2',
  'c48e9824baa5d783a161b892ecddb9920e146dc6c4a44b82d8161b82444df413',
  'ecaf6e467de58630d4ccbf68a6fd59a0788ebb8dabf3758a4d27e297d2e85256',
]);

const PRIVATE_ADDRESS =
  /(?<![\d.])(?:10\.\d{1,3}|192\.168|172\.(?:1[6-9]|2\d|3[01])|100\.(?:6[4-9]|[7-9]\d|1[01]\d|12[0-7]))\.\d{1,3}\.\d{1,3}(?![\d.])/g;
const EMAIL = /[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}/g;
// The identifiers of the GNOME Shell extension and of the helper of `mise run test:e2e` have the
// form of an address but are none.
const ALLOWED_EMAIL = [
  /@example\.(com|org|net)$/,
  /@users\.noreply\.github\.com$/,
  /^git@github\.com$/,
  /^udspace@vasylherman\.github\.io$/,
  /^udspace-e2e@vasylherman\.github\.io$/,
];
// Generated files: their content is not written by hand.
const SKIP = /(^|\/)(Cargo\.lock|package-lock\.json)$/;

const hashes = new Map();
const isName = (word) => {
  if (!hashes.has(word)) hashes.set(word, NAMES.has(createHash('sha256').update(word).digest('hex')));
  return hashes.get(word);
};

const problems = [];
const check = (where, text) => {
  text.split('\n').forEach((line, index) => {
    const at = `${where}:${index + 1}`;
    for (const word of line.toLowerCase().match(/[a-z0-9]+/g) ?? []) {
      if (isName(word)) problems.push(`${at}: names another window manager`);
    }
    for (const address of line.match(PRIVATE_ADDRESS) ?? []) problems.push(`${at}: private address ${address}`);
    for (const email of line.match(EMAIL) ?? []) {
      if (!ALLOWED_EMAIL.some((allowed) => allowed.test(email))) problems.push(`${at}: email address ${email}`);
    }
  });
};

for (const file of git('ls-files', '-z').split('\0').filter(Boolean)) {
  if (SKIP.test(file)) continue;
  let content;
  try {
    content = readFileSync(join(root, file));
  } catch {
    continue; // deleted in the working tree
  }
  if (content.includes(0)) continue; // binary
  check(file, content.toString('utf8'));
}

// The branch name and the commit messages of the branch are public too.
check('branch name', git('branch', '--show-current'));
try {
  check('commit message', git('log', '--format=%B', 'origin/main..HEAD'));
} catch {
  console.log('==> no origin/main here: commit messages are not checked');
}

if (problems.length > 0) {
  console.error([...new Set(problems)].join('\n'));
  console.error(`error: ${new Set(problems).size} broken repository rule(s)`);
  process.exit(1);
}
console.log('==> repository rules hold');
