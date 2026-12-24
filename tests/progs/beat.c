// beat SECONDS: asks for 5 ms again and again; prints how late the answers were
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
static double now(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e3+t.tv_nsec/1e6;}
int main(int c,char**v){double e=now()+atof(v[1])*1e3,m=0,sum=0;int n=0,a=0,b=0,d=0;while(now()<e){double t=now();struct timespec s={0,5000000};nanosleep(&s,0);t=now()-t-5;n++;if(t>m)m=t;if(t>20){a++;sum+=t;}if(t>50)b++;if(t>200)d++;}
printf("beat: %d, latest %.0f ms, over 20: %d, over 50: %d, over 200: %d, late in all %.0f ms\n",n,m,a,b,d,sum);}
