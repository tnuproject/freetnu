/* Calls a function no kernel has: must be refused before any of it runs. */
void freetnu_kmod_log(const char *);
void no_such_kernel_function(int);
void another_missing_function(void);

int kmod_init(void)
{
	freetnu_kmod_log("kmodtest: THIS MUST NOT APPEAR (unresolved image ran)");
	no_such_kernel_function(1);
	another_missing_function();
	return 0;
}
