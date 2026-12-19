package emon.marks.financial;

import emon.Labelembed;
import emon.Port;

final class Blake2s32 {
    static int digest(byte[] bytes) {
        var cells = new Port.Cells();
        for (byte value : bytes) Port.cellsPush(cells, Byte.toUnsignedInt(value));
        return Labelembed.leBlake2s32(cells, 0, bytes.length);
    }
}
