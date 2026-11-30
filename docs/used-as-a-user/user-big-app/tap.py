#!/usr/bin/env python3
"""What passes between a node and its bucket, by time: tap.py <listen port> <bucket port> <log>. Writes each request's first line and each
answer's first line, never a header's value, so no credential goes in the log."""
import asyncio, re, sys, time

listen, target, out = int(sys.argv[1]), int(sys.argv[2]), open(sys.argv[3], "w", buffering=1)
count = [0]
REQ = re.compile(rb"(GET|PUT|POST|DELETE|HEAD) (\S+) HTTP/1\.[01]\r\n")
RSP = re.compile(rb"HTTP/1\.[01] (\d+)")


def say(number, what):
    out.write(f"{time.time():.3f} c{number} {what}\n")


async def pump(reader, writer, number, is_request):
    seen = 0
    try:
        while True:
            data = await reader.read(65536)
            if not data:
                break
            seen += len(data)
            if is_request:
                for found in REQ.finditer(data):
                    expect = b"expect:" in data.lower()
                    say(number, f"> {found.group(1).decode()} {found.group(2).decode()[:120]} bytes={len(data)}{' expect' if expect else ''}")
            else:
                for found in RSP.finditer(data):
                    say(number, f"< {found.group(1).decode()} bytes={len(data)}")
            writer.write(data)
            await writer.drain()
    except Exception as error:
        say(number, f"! {type(error).__name__}")
    finally:
        say(number, f"{'client' if is_request else 'bucket'} closed after {seen} bytes")
        try:
            writer.close()
        except Exception:
            pass


async def handle(reader, writer):
    count[0] += 1
    number = count[0]
    say(number, "open")
    up_reader, up_writer = await asyncio.open_connection("127.0.0.1", target)
    await asyncio.gather(pump(reader, up_writer, number, True), pump(up_reader, writer, number, False))


async def main():
    server = await asyncio.start_server(handle, "127.0.0.1", listen)
    async with server:
        await server.serve_forever()


asyncio.run(main())
