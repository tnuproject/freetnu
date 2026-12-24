/* A driver image for the loader's test (tests/qemu/kmod.txt): data that
 * needs relocating, a kernel function, and a function for the next image. */
void freetnu_kmod_log(const char *);

static int counter = 41;
static const char *const lines[] = { "kmodtest: hello from an image", "kmodtest: second line" };
static int *where = &counter;

int kmod_test_next(void) { return ++*where; }

/* a buffer on the stack: the function gets a stack guard, which reads the
 * image's own __guard_local */
static int checksum(const char *s)
{
	char copy[64];
	int i, sum = 0;
	for (i = 0; i < 63 && s[i]; i++) copy[i] = s[i];
	copy[i] = 0;
	for (i = 0; copy[i]; i++) sum += copy[i];
	return sum;
}

int kmod_init(void)
{
	freetnu_kmod_log(lines[0]);
	if (kmod_test_next() != 42) return -5;
	if (checksum(lines[1]) == 0) return -5;
	freetnu_kmod_log(lines[1]);
	return 0;
}
