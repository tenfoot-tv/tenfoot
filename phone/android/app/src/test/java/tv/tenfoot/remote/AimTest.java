package tv.tenfoot.remote;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import org.junit.Test;

public class AimTest {
    private static final long STEP = 20_000_000L;

    /** A second of turning at one speed: how far the pointer went. */
    private static float[] turn(Aim aim, float x, float y, float z) {
        float[] sum = {0, 0};
        for (int i = 1; i <= 50; i++) {
            float[] by = aim.turned(x, y, z, i * STEP);
            if (by == null) continue;
            sum[0] += by[0];
            sum[1] += by[1];
        }
        return sum;
    }

    @Test
    public void turningRightGoesRightFlatOrUpright() {
        float[] flat = turn(new Aim(), 0, 0, -0.5f);
        assertEquals(900, flat[0], 80);
        assertEquals(0, flat[1], 0.01);
        Aim upright = new Aim();
        for (int i = 0; i < 100; i++) upright.gravity(0, 9.8f, 0);
        assertEquals(flat[0], turn(upright, 0, -0.5f, 0)[0], 5);
    }

    @Test
    public void tiltingUpGoesUpAndAStillHandStays() {
        assertEquals(-900, turn(new Aim(), 0.5f, 0, 0)[1], 80);
        assertNull("the first reading has nothing to compare with", new Aim().turned(1, 1, 1, STEP));
        float[] still = turn(new Aim(), 0.015f, 0, -0.015f);
        assertEquals(0, Math.abs(still[0]) + Math.abs(still[1]), 0);
    }
}
