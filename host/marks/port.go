// Ports used by the standalone marks bundle.
package port

import "strings"

type Cells struct{ V []int32 }
type Buf struct{ B []byte }

func NewCells() *Cells                { return &Cells{} }
func CellsLen(c *Cells) int32         { return int32(len(c.V)) }
func CellsAt(c *Cells, i int32) int32 { return c.V[i] }
func CellsSet(c *Cells, i, v int32)   { c.V[i] = v }
func CellsPush(c *Cells, v int32) int32 {
	i := CellsLen(c)
	c.V = append(c.V, v)
	return i
}
func CellsDrop(c *Cells, n int32) { c.V = c.V[:n] }
func CellsGrow(c *Cells, n, v int32) {
	for i := int32(0); i < n; i++ {
		c.V = append(c.V, v)
	}
}
func BlobU8(blob []byte, i int32) int32           { return int32(blob[i]) }
func BufLen(buf *Buf) int32                       { return int32(len(buf.B)) }
func BufAt(buf *Buf, i int32) int32               { return int32(buf.B[i]) }
func TextAscii(out *strings.Builder, text string) { out.WriteString(text) }
