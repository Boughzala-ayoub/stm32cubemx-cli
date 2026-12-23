import com.sun.tools.attach.VirtualMachine;
import com.sun.tools.attach.VirtualMachineDescriptor;

/** Loads the helper into a CubeMX that the user started. Arguments: jar, options for the helper. */
public final class Attach {
    public static void main(String[] args) throws Exception {
        for (VirtualMachineDescriptor d : VirtualMachine.list()) {
            boolean me = d.id().equals(String.valueOf(ProcessHandle.current().pid())); // a folder on our own command line may have the name
            if (me || !d.displayName().contains("STM32CubeMX")) continue;
            VirtualMachine vm = VirtualMachine.attach(d);
            try {
                vm.loadAgent(args[0], args[1]);
            } finally {
                vm.detach();
            }
            return;
        }
        System.exit(3); // CubeMX is not running
    }
}
