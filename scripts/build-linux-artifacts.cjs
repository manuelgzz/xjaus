'use strict';

const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { linuxBuilderArgs } = require('./packaging.cjs');

const root = path.resolve(__dirname, '..');

function run(command, args) {
  const result = spawnSync(command, args, { cwd: root, stdio: 'inherit' });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status || 1);
}

run('npm', ['ci']);
run('npm', ['run', 'build']);
run('npm', ['run', 'electron:build-backend:linux']);
run(process.execPath, [
  '-r', path.join(root, 'scripts/secure-appimage-preload.cjs'),
  '-r', path.join(root, 'scripts/fpm-desktop-mode-preload.cjs'),
  path.join(root, 'node_modules/electron-builder/cli.js'),
  ...linuxBuilderArgs({appImageOnly: true}),
]);
