import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassTransform;
import java.lang.classfile.CodeBuilder;
import java.lang.classfile.CodeElement;
import java.lang.classfile.CodeTransform;
import java.lang.classfile.Opcode;
import java.lang.classfile.instruction.ConstantInstruction;
import java.lang.constant.ConstantDescs;
import java.lang.constant.MethodTypeDesc;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashSet;
import java.util.Set;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;
import java.util.zip.ZipOutputStream;

/**
 * Writes a copy of HeadlessMC that starts Minecraft 26.4 and later, which ask two things its
 * stand-ins for LWJGL do not answer: {@code java PatchHeadlessMc.java <headlessmc.jar> <copy>}.
 * To remove once HeadlessMC answers them.
 */
public final class PatchHeadlessMc {
    private static final String REDIRECTIONS = "io/github/headlesshq/headlessmc/lwjgl/redirections/";
    private static final String SDL = REDIRECTIONS + "SdlRedirections.class";
    private static final String LWJGL = REDIRECTIONS + "LwjglRedirections.class";
    /** The jar inside HeadlessMC's, which holds the same classes. */
    private static final String AGENT = "patcher/lwjgl/headlessmc-lwjgl.jar";

    private static final String LOAD_LIBRARY = "Lorg/lwjgl/sdl/SDLVideo;SDL_GL_LoadLibrary(";
    private static final int GL_MAX_TEXTURE_BUFFER_SIZE = 0x8C2B;
    /** What a common graphics card answers. */
    private static final int TEXTURE_BUFFER_SIZE = 1 << 27;

    private static final Set<String> patched = new HashSet<>();

    public static void main(String[] args) throws IOException {
        try (InputStream in = Files.newInputStream(Path.of(args[0]));
                OutputStream out = Files.newOutputStream(Path.of(args[1]))) {
            copy(in, out, "");
        }
        Set<String> expected = Set.of(SDL, LWJGL, AGENT + "!" + SDL, AGENT + "!" + LWJGL);
        if (!patched.equals(expected)) {
            throw new IllegalStateException("patched " + patched + " instead of " + expected);
        }
    }

    private static void copy(InputStream from, OutputStream to, String prefix) throws IOException {
        ZipInputStream in = new ZipInputStream(from);
        ZipOutputStream out = new ZipOutputStream(to);
        for (ZipEntry entry = in.getNextEntry(); entry != null; entry = in.getNextEntry()) {
            String name = entry.getName();
            byte[] bytes = in.readAllBytes();
            if (name.equals(AGENT)) {
                ByteArrayOutputStream agent = new ByteArrayOutputStream();
                copy(new ByteArrayInputStream(bytes), agent, AGENT + "!");
                bytes = agent.toByteArray();
            }
            byte[] changed = patch(name, bytes);
            if (changed != bytes) {
                patched.add(prefix + name);
            }
            out.putNextEntry(new ZipEntry(name));
            out.write(changed);
            out.closeEntry();
        }
        out.finish();
    }

    /** {@code bytes} changed, or itself when there is nothing to change in {@code name}. */
    static byte[] patch(String name, byte[] bytes) {
        return switch (name) {
            case SDL -> loadLibraryFromBuffer(bytes);
            case LWJGL -> textureBufferSize(bytes);
            default -> bytes;
        };
    }

    /** 26.4 names the OpenGL library in a buffer, no longer in a string. */
    private static byte[] loadLibraryFromBuffer(byte[] bytes) {
        boolean[] found = {false};
        byte[] changed = transform(bytes, ClassTransform.transformingMethodBodies((code, element) -> {
            if (element instanceof ConstantInstruction constant
                    && (LOAD_LIBRARY + "Ljava/lang/CharSequence;)Z").equals(constant.constantValue())) {
                found[0] = true;
                code.loadConstant(LOAD_LIBRARY + "Ljava/nio/ByteBuffer;)Z");
            } else {
                code.with(element);
            }
        }));
        return found[0] ? changed : bytes;
    }

    /** 26.4 sizes its chunk buffers from this limit, to which HeadlessMC answers 0. */
    private static byte[] textureBufferSize(byte[] bytes) {
        boolean[] found = {false};
        CodeTransform answer = new CodeTransform() {
            @Override
            public void atStart(CodeBuilder code) {
                found[0] = true;
                // args is the fourth parameter: (Object obj, String desc, Class type, Object... args)
                code.aload(3).iconst_0().aaload()
                        .checkcast(ConstantDescs.CD_Integer)
                        .invokevirtual(ConstantDescs.CD_Integer, "intValue", MethodTypeDesc.of(ConstantDescs.CD_int))
                        .loadConstant(GL_MAX_TEXTURE_BUFFER_SIZE)
                        .ifThen(Opcode.IF_ICMPEQ, then -> then.loadConstant(TEXTURE_BUFFER_SIZE).ireturn());
            }

            @Override
            public void accept(CodeBuilder code, CodeElement element) {
                code.with(element);
            }
        };
        byte[] changed = transform(bytes, ClassTransform.transformingMethodBodies(
                method -> method.methodName().equalsString("glGetInteger"), answer));
        return found[0] ? changed : bytes;
    }

    private static byte[] transform(byte[] bytes, ClassTransform transform) {
        ClassFile files = ClassFile.of();
        return files.transformClass(files.parse(bytes), transform);
    }
}
