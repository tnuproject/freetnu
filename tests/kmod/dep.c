/* Built on hello.kmod: the loader loads that first and binds its function. */
void freetnu_kmod_log(const char *);
int kmod_test_next(void);

int kmod_init(void)
{
	/* hello's start took 42 */
	if (kmod_test_next() != 43) return -5;
	freetnu_kmod_log("kmodtest: dep got 43 from hello");
	return 0;
}
