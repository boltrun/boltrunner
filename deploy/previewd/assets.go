package main

import (
	"compress/gzip"
	"context"
	"io"
	"io/fs"
	"mime"
	"net/http"
	"os"
	"path/filepath"
	"strconv"
	"strings"
)

func prepareGzip(ctx context.Context, source, destination string) error {
	return filepath.WalkDir(source, func(filename string, entry fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if err := ctx.Err(); err != nil {
			return err
		}
		if !entry.Type().IsRegular() {
			return nil
		}
		switch filepath.Ext(filename) {
		case ".wasm", ".js", ".css", ".json", ".wgsl", ".gltf", ".svg", ".bin":
		default:
			return nil
		}
		relative, err := filepath.Rel(source, filename)
		if err != nil {
			return err
		}
		return compressAsset(filename, filepath.Join(destination, relative))
	})
}

func compressAsset(source, destination string) error {
	input, err := os.Open(source)
	if err != nil {
		return err
	}
	defer input.Close()
	if err := os.MkdirAll(filepath.Dir(destination), 0700); err != nil {
		return err
	}
	output, err := os.OpenFile(destination, os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0600)
	if err != nil {
		return err
	}
	writer, err := gzip.NewWriterLevel(output, gzip.BestSpeed)
	if err != nil {
		output.Close()
		return err
	}
	rawSize, copyErr := io.Copy(writer, input)
	gzipErr := writer.Close()
	info, statErr := output.Stat()
	closeErr := output.Close()
	for _, err := range []error{copyErr, gzipErr, statErr, closeErr} {
		if err != nil {
			return err
		}
	}
	if info.Size() >= rawSize {
		return os.Remove(destination)
	}
	return nil
}

func acceptsGzip(headers []string) bool {
	wildcard := false
	for _, header := range headers {
		for _, entry := range strings.Split(header, ",") {
			name, params, hasParams := strings.Cut(entry, ";")
			name = strings.TrimSpace(name)
			if !strings.EqualFold(name, "gzip") && name != "*" {
				continue
			}
			allowed := true
			if hasParams {
				key, value, found := strings.Cut(strings.TrimSpace(params), "=")
				quality, err := strconv.ParseFloat(strings.TrimSpace(value), 64)
				allowed = found && strings.EqualFold(strings.TrimSpace(key), "q") &&
					err == nil && quality > 0 && quality <= 1
			}
			if strings.EqualFold(name, "gzip") {
				return allowed
			}
			wildcard = allowed
		}
	}
	return wildcard
}

func serveVersionedAsset(w http.ResponseWriter, r *http.Request, directory, compressed, build string) bool {
	prefix := "/pkg/" + build + "/"
	relative, found := strings.CutPrefix(r.URL.Path, prefix)
	if !found || !fs.ValidPath(relative) || relative == "." {
		return false
	}
	name := filepath.FromSlash(relative)
	original, err := os.Open(filepath.Join(directory, "pkg", build, name))
	if err != nil {
		return false
	}
	defer original.Close()
	info, err := original.Stat()
	if err != nil || !info.Mode().IsRegular() {
		return false
	}

	w.Header().Set("Cache-Control", "public, max-age=31536000, immutable")
	if encoded, err := os.Open(filepath.Join(compressed, name)); err == nil {
		defer encoded.Close()
		if encodedInfo, err := encoded.Stat(); err == nil && encodedInfo.Mode().IsRegular() {
			w.Header().Add("Vary", "Accept-Encoding")
			if acceptsGzip(r.Header.Values("Accept-Encoding")) {
				contentType := mime.TypeByExtension(filepath.Ext(name))
				if contentType == "" {
					contentType = "application/octet-stream"
				}
				w.Header().Set("Content-Type", contentType)
				w.Header().Set("Content-Encoding", "gzip")
				w.Header().Set("Content-Length", strconv.FormatInt(encodedInfo.Size(), 10))
				http.ServeContent(w, r, name, info.ModTime(), encoded)
				return true
			}
		}
	}
	http.ServeContent(w, r, name, info.ModTime(), original)
	return true
}
