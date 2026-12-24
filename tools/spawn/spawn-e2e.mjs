#!/usr/bin/env node
// Direct LAN spawn.ini generator. See tools/spawn/README.md for the launch procedure.
import { createHash } from 'node:crypto';
import { copyFileSync, cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { isIPv4 } from 'node:net';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..');

// Match the native transport's address policy before writing any game files.
function lanAddress(ip) {
  if (!isIPv4(ip)) return false;
  const [a, b] = ip.split('.').map(Number);
  return a === 127 || a === 10 || (a === 172 && b >= 16 && b <= 31)
    || (a === 192 && b === 168) || (a === 169 && b === 254);
}

function options(argv) {
  const [mode, ...rest] = argv;
  const parsed = { players: 2, basePort: 1300, speed: 2, map: join(ROOT, 'tests/maps/match.map'),
    seed: 4242, spectators: '', ips: '', ai: 0 };
  const numeric = ['players', 'basePort', 'speed', 'seed', 'ai'];
  const strings = ['out', 'ra2', 'map', 'ips', 'starts', 'spectators', 'bots', 'mod'];
  for (let i = 0; i < rest.length; i += 2) {
    const key = rest[i].replace(/^--/, '').replace(/-(.)/g, (_, c) => c.toUpperCase());
    if (!rest[i].startsWith('--') || (!numeric.includes(key) && !strings.includes(key)) || rest[i + 1] === undefined)
      throw new Error(`Unknown or incomplete option: ${rest[i]}`);
    parsed[key] = numeric.includes(key) ? Number(rest[i + 1]) : rest[i + 1];
  }
  if (mode !== 'direct' || !parsed.out || !parsed.ra2)
    throw new Error('usage: spawn-e2e.mjs direct --out DIR --ra2 RETAIL_DIR [options]');
  if (!numeric.every((key) => Number.isSafeInteger(parsed[key])))
    throw new Error('players, base port, speed, seed and AI count must be integers');
  if (parsed.players < 2 || parsed.ai < 0 || parsed.players + parsed.ai > 30)
    throw new Error('At least two players and at most 30 houses including AI are required');
  if (parsed.basePort < 1 || parsed.basePort + parsed.players - 1 > 65535)
    throw new Error('All player ports must be in 1..65535');
  // src/sim/game_options.rs::is_selectable_game_speed
  if (!(parsed.speed >= 0 && parsed.speed <= 6) && parsed.speed !== 8)
    throw new Error('--speed must be one of 0..6 or 8');
  parsed.spectatorSet = new Set(String(parsed.spectators).split(',').filter(Boolean).map(Number));
  parsed.ipList = parsed.ips ? parsed.ips.split(',') : [];
  if (parsed.ipList.length > parsed.players || !parsed.ipList.every(lanAddress))
    throw new Error('--ips accepts only loopback, private or link-local IPv4 addresses');
  parsed.startList = String(parsed.starts ?? '').split(',').filter(Boolean).map(Number);
  parsed.botList = String(parsed.bots ?? '').split(',').filter(Boolean).map((file) => resolve(file));
  if (parsed.botList.length > parsed.ai) throw new Error('--bots names more bots than --ai seats computers');
  return parsed;
}

// A participant's spawn.ini: SourceIndex s is house Multi1 locally, every
// other human an [OtherK] in ascending source order.
function spawnIni(opts, local) {
  const name = (source) => `Player${source}`;
  let text = `[Settings]\nName=${name(local)}\nSide=${local % 2}\nColor=${local % 8}\n` +
    `PlayerCount=${opts.players}\nSourceIndex=${local}\nSeed=${opts.seed}\nGameSpeed=${opts.speed}\n` +
    `Scenario=spawnmap.ini\nSpecialHouseIsAlly=No\nCredits=10000\n` +
    `${opts.ai ? `AIPlayers=${opts.ai}\n` : ''}Port=${opts.basePort + local}\n`;
  let other = 0;
  // [IsSpectator] names houses by this file's own numbering: local Multi1,
  // [OtherK] Multi{K+1}.
  const spectators = [];
  if (opts.spectatorSet.has(local)) spectators.push('Multi1=yes');
  for (let source = 0; source < opts.players; source++) {
    if (source === local) continue;
    other += 1;
    if (opts.spectatorSet.has(source)) spectators.push(`Multi${other + 1}=yes`);
    text += `[Other${other}]\nName=${name(source)}\nSide=${source % 2}\nColor=${source % 8}\n` +
      `SourceIndex=${source}\nIp=${opts.ipList[source] ?? '127.0.0.1'}\nPort=${opts.basePort + source}\n`;
  }
  if (spectators.length) text += `[IsSpectator]\n${spectators.join('\n')}\n`;
  // [SpawnLocations] in this file's numbering too: local Multi1, then the others by source.
  if (opts.startList.length) {
    const order = [local, ...Array.from({ length: opts.players }, (_, source) => source).filter((source) => source !== local)];
    text += `[SpawnLocations]\n${order.map((source, house) => `Multi${house + 1}=${opts.startList[source] ?? -2}`).join('\n')}\n`;
  }
  // AI houses follow every human: Multi{PlayerCount+1}...
  if (opts.ai) {
    const keys = Array.from({ length: opts.ai }, (_, index) => `Multi${opts.players + index + 1}`);
    text += `[HouseHandicaps]\n${keys.map((key) => `${key}=1`).join('\n')}\n`;
    text += `[HouseCountries]\n${keys.map((key, index) => `${key}=${(opts.players + index) % 2}`).join('\n')}\n`;
    text += `[HouseColors]\n${keys.map((key, index) => `${key}=${(opts.players + index) % 8}`).join('\n')}\n`;
    // Bot seats: the first computers, in order, with each file's digest.
    if (opts.botList.length) {
      const bots = opts.botList.map((file, index) => [keys[index], file]);
      text += `[HouseBots]\n${bots.map(([key, file]) => `${key}=${basename(file)}`).join('\n')}\n`;
      text += `[HouseBotDigests]\n${bots.map(([key, file]) =>
        `${key}=${createHash('sha256').update(readFileSync(file)).digest('hex')}`).join('\n')}\n`;
    }
  }
  return text;
}

function playerDirectory(opts, source, ini) {
  const directory = resolve(opts.out, `p${source}`);
  mkdirSync(directory, { recursive: true });
  writeFileSync(join(directory, 'spawn.ini'), ini);
  copyFileSync(opts.map, join(directory, 'spawnmap.ini'));
  // Machine-specific paths stay in this scratch directory, never the repo.
  let mod = '';
  if (opts.mod) {
    const name = basename(resolve(opts.mod));
    rmSync(join(directory, 'Mods', name), { recursive: true, force: true });
    cpSync(resolve(opts.mod), join(directory, 'Mods', name), { recursive: true });
    mod = `mod = ${JSON.stringify(name)}\n`;
  }
  for (const file of opts.botList) {
    mkdirSync(join(directory, 'Bots'), { recursive: true });
    copyFileSync(file, join(directory, 'Bots', basename(file)));
  }
  writeFileSync(join(directory, 'config.toml'),
    `[paths]\nra2_dir = ${JSON.stringify(resolve(opts.ra2))}\nsettings_dir = "."\n${mod}`);
  // A small frontend surface; run.sh keeps the window invisible.
  writeFileSync(join(directory, 'VERA.INI'), '[Video]\nScreenWidth=640\nScreenHeight=480\n');
  return directory;
}

function direct(opts) {
  for (let local = 0; local < opts.players; local++) {
    const ini = spawnIni(opts, local);
    console.log(`wrote ${playerDirectory(opts, local, ini)}`);
  }
}

direct(options(process.argv.slice(2)));
