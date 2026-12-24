/* Loads, and its start reports that the device is not there. */
void freetnu_kmod_log(const char *);

int kmod_init(void)
{
	freetnu_kmod_log("kmodtest: failing image started");
	return -19;
}
