// Test only, installed by `mise run test:e2e` for the length of the run and never packaged.
// Turns on the unsafe mode of the shell, in which org.gnome.Shell.Eval runs JavaScript: the run
// reads frames and presses keys through it.
export default class Helper {
    enable() {
        global.context.unsafe_mode = true;
    }

    disable() {
        global.context.unsafe_mode = false;
    }
}
