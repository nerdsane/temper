// Command ltx_vectors drives the reference LTX implementation for temperd's tests.
//
//	ltx_vectors generate DIR       write the test vectors in crates/dst/tests/vectors
//	ltx_vectors recode FILE ...    re-encode each file and require the same bytes
//
// Nothing here uses temperd's code, so that what it writes and accepts says something
// about temperd. scripts/ltx_reference.py runs it.
package main

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"path/filepath"

	"github.com/superfly/ltx"
)

const pageSize = 4096

// The clock in every vector: 2023-11-14T22:13:20.000Z.
const when = 1_700_000_000_000

type vector struct {
	Name         string   `json:"name"`
	MinTXID      uint64   `json:"min_txid"`
	MaxTXID      uint64   `json:"max_txid"`
	Timestamp    int64    `json:"timestamp_ms"`
	Commit       uint32   `json:"commit"`
	PreApply     string   `json:"pre_apply"`
	PostApply    string   `json:"post_apply"`
	FileChecksum string   `json:"file_checksum"`
	Pages        []uint32 `json:"pages"`
	PageHashes   []string `json:"page_sha256"`
	// What a database holds after this file, read by the reference code.
	ImageSHA256 string `json:"image_sha256"`
}

// The kinds of page SQLite gives, and the kinds of match LZ4 finds.
func page(kind string, seed uint32) []byte {
	b := make([]byte, pageSize)
	switch kind {
	case "zeros":
	case "runs":
		for i := range b {
			b[i] = byte(seed) + byte(i/97)
		}
	case "text":
		line := fmt.Sprintf("row %d: the quick brown fox jumps over the lazy dog. ", seed)
		for i := range b {
			b[i] = line[i%len(line)]
		}
	case "noise":
		// Will not compress, so the block is longer than the page. A fixed generator,
		// so that the vectors never change.
		x := seed*2654435761 + 1
		for i := range b {
			x ^= x << 13
			x ^= x >> 17
			x ^= x << 5
			b[i] = byte(x)
		}
	case "sparse":
		for i := 0; i < pageSize; i += 251 {
			b[i] = byte(seed) ^ byte(i>>3)
		}
	default:
		panic(kind)
	}
	return b
}

type change struct {
	number uint32
	data   []byte
}

func rollingOf(image []byte) ltx.Checksum {
	sum, err := ltx.ChecksumReader(bytes.NewReader(image), pageSize)
	if err != nil {
		panic(err)
	}
	return sum
}

// A run of files, each following on from the one before, written by the reference encoder.
type chain struct {
	dir    string
	image  []byte
	output []vector
}

func (c *chain) write(name string, minTXID, maxTXID uint64, commit uint32, pages []change) {
	var pre ltx.Checksum
	if minTXID != 1 {
		pre = rollingOf(c.image)
	} else {
		c.image = nil
	}
	size := int(commit) * pageSize
	if size <= len(c.image) {
		c.image = c.image[:size]
	} else {
		c.image = append(c.image, make([]byte, size-len(c.image))...)
	}
	for _, p := range pages {
		copy(c.image[int(p.number-1)*pageSize:], p.data)
	}
	var buf bytes.Buffer
	enc, err := ltx.NewEncoder(&buf)
	must(err)
	must(enc.EncodeHeader(ltx.Header{
		Version:          ltx.Version,
		PageSize:         pageSize,
		Commit:           commit,
		MinTXID:          ltx.TXID(minTXID),
		MaxTXID:          ltx.TXID(maxTXID),
		Timestamp:        when + int64(maxTXID),
		PreApplyChecksum: pre,
	}))
	v := vector{Name: name, MinTXID: minTXID, MaxTXID: maxTXID, Timestamp: when + int64(maxTXID), Commit: commit}
	for _, p := range pages {
		must(enc.EncodePage(ltx.PageHeader{Pgno: p.number}, p.data))
		v.Pages = append(v.Pages, p.number)
		hash := sha256.Sum256(p.data)
		v.PageHashes = append(v.PageHashes, hex.EncodeToString(hash[:]))
	}
	post := rollingOf(c.image)
	enc.SetPostApplyChecksum(post)
	must(enc.Close())
	must(ltx.NewDecoder(bytes.NewReader(buf.Bytes())).Verify())
	must(os.WriteFile(filepath.Join(c.dir, name), buf.Bytes(), 0o644))
	imageHash := sha256.Sum256(c.image)
	v.PreApply = pre.String()
	v.PostApply = post.String()
	v.FileChecksum = enc.Trailer().FileChecksum.String()
	v.ImageSHA256 = hex.EncodeToString(imageHash[:])
	c.output = append(c.output, v)
}

func whole(kinds ...string) []change {
	var out []change
	for i, kind := range kinds {
		out = append(out, change{uint32(i + 1), page(kind, uint32(i+1))})
	}
	return out
}

// A file temperd must refuse though the format allows it, written by the reference encoder.
func refused(dir, name string, hdr ltx.Header, post ltx.Checksum, pages int) {
	var buf bytes.Buffer
	enc, err := ltx.NewEncoder(&buf)
	must(err)
	hdr.Version = ltx.Version
	hdr.Timestamp = when
	must(enc.EncodeHeader(hdr))
	for i := 1; i <= pages; i++ {
		must(enc.EncodePage(ltx.PageHeader{Pgno: uint32(i)}, make([]byte, hdr.PageSize)))
	}
	enc.SetPostApplyChecksum(post)
	must(enc.Close())
	must(ltx.NewDecoder(bytes.NewReader(buf.Bytes())).Verify())
	must(os.WriteFile(filepath.Join(dir, name), buf.Bytes(), 0o644))
}

func generate(dir string) {
	must(os.MkdirAll(dir, 0o755))
	c := chain{dir: dir}
	// A snapshot: TXID 1, every page.
	c.write("chain-1.ltx", 1, 1, 4, whole("text", "zeros", "noise", "runs"))
	// Two pages changed.
	c.write("chain-2.ltx", 2, 2, 4, []change{{2, page("sparse", 2)}, {4, page("text", 44)}})
	// The database grew, and page 5 was never written, so it reads as zeros.
	c.write("chain-3.ltx", 3, 3, 7, []change{{1, page("runs", 9)}, {6, page("noise", 6)}, {7, page("zeros", 7)}})
	// A later snapshot, as e7/4.snapshot would hold: TXIDs 1 to 4, and every page.
	c.write("chain-4.ltx", 1, 4, 6, whole("sparse", "sparse", "text", "noise", "zeros", "runs"))
	// After that snapshot, and the database shrank.
	c.write("chain-5.ltx", 5, 5, 3, []change{{2, page("text", 55)}})

	// The format allows these, and temperd has no use for them.
	refused(dir, "refused-page-size.ltx", ltx.Header{PageSize: 512, Commit: 1, MinTXID: 2, MaxTXID: 2, PreApplyChecksum: ltx.ChecksumFlag | 1}, ltx.ChecksumFlag|2, 1)
	refused(dir, "refused-no-checksum.ltx", ltx.Header{Flags: ltx.HeaderFlagNoChecksum, PageSize: pageSize, Commit: 1, MinTXID: 2, MaxTXID: 2}, 0, 1)
	refused(dir, "refused-range.ltx", ltx.Header{PageSize: pageSize, Commit: 1, MinTXID: 2, MaxTXID: 3, PreApplyChecksum: ltx.ChecksumFlag | 1}, ltx.ChecksumFlag|2, 1)

	// A database SQLite wrote: real pages, in a snapshot from the reference encoder.
	db, err := os.ReadFile(filepath.Join(dir, "real.sqlite"))
	must(err)
	real := chain{dir: dir}
	var pages []change
	for i := 0; i < len(db)/pageSize; i++ {
		pages = append(pages, change{uint32(i + 1), db[i*pageSize : (i+1)*pageSize]})
	}
	real.write("real.ltx", 1, 1, uint32(len(pages)), pages)

	manifest, err := json.MarshalIndent(append(c.output, real.output...), "", " ")
	must(err)
	must(os.WriteFile(filepath.Join(dir, "manifest.json"), append(manifest, '\n'), 0o644))
}

// Read a file with the reference decoder, write its contents with the reference encoder,
// and require the same bytes. This covers the header, LZ4 blocks, index and trailer.
func recode(name string) error {
	original, err := os.ReadFile(name)
	if err != nil {
		return err
	}
	dec := ltx.NewDecoder(bytes.NewReader(original))
	if err := dec.DecodeHeader(); err != nil {
		return fmt.Errorf("decode header: %w", err)
	}
	hdr := dec.Header()
	var out bytes.Buffer
	enc, err := ltx.NewEncoder(&out)
	if err != nil {
		return err
	}
	if err := enc.EncodeHeader(hdr); err != nil {
		return fmt.Errorf("encode header: %w", err)
	}
	data := make([]byte, hdr.PageSize)
	for {
		var ph ltx.PageHeader
		err := dec.DecodePage(&ph, data)
		if err == io.EOF {
			break
		} else if err != nil {
			return fmt.Errorf("decode page: %w", err)
		}
		// The encoder sets the size flag again, and refuses a page out of order.
		ph.Flags = 0
		if err := enc.EncodePage(ph, data); err != nil {
			return fmt.Errorf("encode page %d: %w", ph.Pgno, err)
		}
	}
	if err := dec.Close(); err != nil {
		return fmt.Errorf("close decoder: %w", err)
	}
	enc.SetPostApplyChecksum(dec.Trailer().PostApplyChecksum)
	if err := enc.Close(); err != nil {
		return fmt.Errorf("close encoder: %w", err)
	}
	if !bytes.Equal(original, out.Bytes()) {
		at := 0
		for at < len(original) && at < out.Len() && original[at] == out.Bytes()[at] {
			at++
		}
		return fmt.Errorf("%d bytes, and the reference encoder wrote %d, first differing at byte %d", len(original), out.Len(), at)
	}
	return nil
}

func must(err error) {
	if err != nil {
		panic(err)
	}
}

func main() {
	switch {
	case len(os.Args) == 3 && os.Args[1] == "generate":
		generate(os.Args[2])
	case len(os.Args) > 2 && os.Args[1] == "recode":
		bad := 0
		for _, name := range os.Args[2:] {
			if err := recode(name); err != nil {
				fmt.Printf("%s: %s\n", name, err)
				bad++
			}
		}
		fmt.Printf("%d ok, %d differ\n", len(os.Args)-2-bad, bad)
		if bad != 0 {
			os.Exit(1)
		}
	default:
		fmt.Fprintln(os.Stderr, "usage: ltx_vectors generate DIR | recode FILE ...")
		os.Exit(2)
	}
}
