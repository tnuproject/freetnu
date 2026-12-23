/*
 * loadfirmware(9): the file from /lib/firmware, where FreeTNU's firmware
 * packages put it. The drivers use OpenBSD's names ("iwx-ty-a0-gf-a0-77"),
 * the packages Linux's; freetnu_firmware() knows both.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/device.h>
#include <sys/malloc.h>

#include <freetnu.h>

int
loadfirmware(const char *name, u_char **bufp, size_t *buflen)
{
	uint8_t *data;
	u_char *buf;
	size_t len;
	int error;

	error = freetnu_firmware(name, &data, &len);
	if (error)
		return (error);
	/* the caller frees it with free(9) */
	buf = malloc(len, M_DEVBUF, M_NOWAIT);
	if (buf != NULL)
		memcpy(buf, data, len);
	freetnu_free(data, len, 16);
	if (buf == NULL)
		return (ENOMEM);
	*bufp = buf;
	*buflen = len;
	return (0);
}
