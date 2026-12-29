#!/usr/bin/env node
/**
 * Zero-dependency WebSocket (ws://localhost:8765) <-> QEMU COM2 UNIX Socket (/tmp/xenithra-ui.sock)
 * bridge for XenithraOS `ui_bridge`.
 */
import crypto from 'node:crypto';
import http from 'node:http';
import net from 'node:net';

const WS_PORT = Number(process.env.WS_PORT || 8765);
const QEMU_SOCK = process.env.QEMU_SOCK || '/tmp/xenithra-ui.sock';

function encodeWsFrame(text) {
  const payload = Buffer.from(text, 'utf8');
  const len = payload.length;
  let header;
  if (len < 126) {
    header = Buffer.from([0x81, len]);
  } else if (len < 65536) {
    header = Buffer.alloc(4);
    header[0] = 0x81;
    header[1] = 126;
    header.writeUInt16BE(len, 2);
  } else {
    header = Buffer.alloc(10);
    header[0] = 0x81;
    header[1] = 127;
    header.writeBigUInt64BE(BigInt(len), 2);
  }
  return Buffer.concat([header, payload]);
}

function decodeWsFrames(buf, onText) {
  let off = 0;
  while (off + 2 <= buf.length) {
    const opcode = buf[off] & 0x0f;
    const masked = (buf[off + 1] & 0x80) !== 0;
    let len = buf[off + 1] & 0x7f;
    let pos = off + 2;
    if (len === 126) {
      if (pos + 2 > buf.length) break;
      len = buf.readUInt16BE(pos);
      pos += 2;
    } else if (len === 127) {
      if (pos + 8 > buf.length) break;
      len = Number(buf.readBigUInt64BE(pos));
      pos += 8;
    }
    const maskBytes = masked ? 4 : 0;
    if (pos + maskBytes + len > buf.length) break;
    const mask = masked ? buf.subarray(pos, pos + 4) : null;
    pos += maskBytes;
    const data = Buffer.from(buf.subarray(pos, pos + len));
    if (mask) {
      for (let i = 0; i < data.length; i++) data[i] ^= mask[i % 4];
    }
    if (opcode === 0x01) onText(data.toString('utf8'));
    off = pos + len;
  }
  return buf.subarray(off);
}

const server = http.createServer((_, res) => {
  res.writeHead(200);
  res.end('XenithraOS ui_bridge WebSocket relay\n');
});

server.on('upgrade', (req, wsSock) => {
  const key = req.headers['sec-websocket-key'];
  if (!key) return wsSock.destroy();
  const accept = crypto
    .createHash('sha1')
    .update(key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11')
    .digest('base64');

  wsSock.write(
    'HTTP/1.1 101 Switching Protocols\r\n' +
      'Upgrade: websocket\r\n' +
      'Connection: Upgrade\r\n' +
      `Sec-WebSocket-Accept: ${accept}\r\n\r\n`,
  );

  const qemu = net.createConnection(QEMU_SOCK);
  let wsBuf = Buffer.alloc(0);
  let rxLineBuf = '';

  qemu.on('error', (err) => {
    console.error(`[bridge] QEMU socket error (${QEMU_SOCK}): ${err.message}`);
  });

  qemu.on('data', (chunk) => {
    rxLineBuf += chunk.toString('utf8');
    let nl;
    while ((nl = rxLineBuf.indexOf('\n')) !== -1) {
      const line = rxLineBuf.slice(0, nl).trim();
      rxLineBuf = rxLineBuf.slice(nl + 1);
      if (line.startsWith('{')) {
        wsSock.write(encodeWsFrame(line));
      }
    }
  });

  wsSock.on('data', (chunk) => {
    wsBuf = Buffer.concat([wsBuf, chunk]);
    wsBuf = decodeWsFrames(wsBuf, (text) => {
      if (!qemu.destroyed) qemu.write(text.trim() + '\n');
    });
  });

  wsSock.on('close', () => qemu.destroy());
});

server.listen(WS_PORT, () => {
  console.log(`[bridge] Listening on ws://localhost:${WS_PORT} -> ${QEMU_SOCK}`);
});
