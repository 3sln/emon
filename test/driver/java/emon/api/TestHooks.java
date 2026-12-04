package emon.api;

/** The test hooks of the Java host (P11.4, D542): the package-private settings the gates' driver sets. NOT part of the published jar:
 *  kin/scripts/emon-java-build copies this file into the driver's tree only. */
public final class TestHooks {
    private TestHooks() {
    }

    /** `Options.noRetarget` (P7.4): leave every pixel unread by the page units. */
    public static void setNoRetarget(Options o, boolean v) {
        o.noRetarget = v;
    }

    /** D933: delete the store's directories of revisions of `id` older than `rev`. */
    public static void pruneOlderRevs(java.nio.file.Path store, String id, int rev) {
        Packs.pruneOlderRevs(store, id, rev);
    }

    public static boolean sharesModelBacking(Model a, Model b) {
        return a.a == b.a && a.lock == b.lock;
    }
}
