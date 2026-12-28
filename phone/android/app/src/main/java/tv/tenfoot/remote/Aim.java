package tv.tenfoot.remote;

/**
 * Turns how the phone is turned into how far the pointer goes, in pixels of a
 * screen 1920 wide. The way it is worked out is adapted from FSP TV Box
 * (github.com/FullStackProduct/FSP-TV-Box), Copyright (c) 2026 Full Stack
 * Products, MIT licence.
 *
 * <p>Left and right is the turn around "up", which gravity gives, so it works
 * with the phone flat or upright. Up and down is the turn around its short side.
 */
final class Aim {
    /** Pixels for each degree. */
    private static final float GAIN = 34f;
    /** Degrees a second below which a hand counts as still. */
    private static final float STILL = 1.3f;
    /** How much of each new reading counts: the rest smooths out a hand's shake. */
    private static final float KEEP = 0.76f;

    private final float[] gravity = {0f, 0f, 9.8f};
    private float yaw;
    private float pitch;
    private long last;

    void restart() {
        last = 0;
        yaw = 0;
        pitch = 0;
    }

    void gravity(float x, float y, float z) {
        gravity[0] = gravity[0] * 0.9f + x * 0.1f;
        gravity[1] = gravity[1] * 0.9f + y * 0.1f;
        gravity[2] = gravity[2] * 0.9f + z * 0.1f;
    }

    /** One gyroscope reading (radians a second, nanoseconds): the pointer's way, or null when still. */
    float[] turned(float x, float y, float z, long at) {
        float dt = last == 0 ? 0 : Math.min(0.05f, (at - last) / 1e9f);
        last = at;
        if (dt <= 0) return null;
        float g = (float) Math.sqrt(
                gravity[0] * gravity[0] + gravity[1] * gravity[1] + gravity[2] * gravity[2]);
        float around = (x * gravity[0] + y * gravity[1] + z * gravity[2]) / Math.max(0.1f, g);
        yaw += ((float) Math.toDegrees(around) - yaw) * KEEP;
        pitch += ((float) Math.toDegrees(x) - pitch) * KEEP;
        float dx = pastStill(yaw);
        float dy = pastStill(pitch);
        return dx == 0 && dy == 0 ? null : new float[] {-dx * dt * GAIN, -dy * dt * GAIN};
    }

    /** Takes the still speed off, so the pointer starts gently instead of with a jump. */
    private static float pastStill(float speed) {
        return Math.abs(speed) <= STILL ? 0 : speed - Math.signum(speed) * STILL;
    }
}
