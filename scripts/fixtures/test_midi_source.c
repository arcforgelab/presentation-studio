// Test fixture. Open a source only. Direct every message exclusively to a
// verified connection of the test process. Never send to all subscribers.
#include <alsa/asoundlib.h>
#include <stdio.h>
#include <unistd.h>

static int subscriber(snd_seq_t *seq, int port, int pid, snd_seq_addr_t *dest) {
  snd_seq_query_subscribe_t *q;
  snd_seq_query_subscribe_alloca(&q);
  snd_seq_query_subscribe_set_client(q, snd_seq_client_id(seq));
  snd_seq_query_subscribe_set_port(q, port);
  snd_seq_query_subscribe_set_type(q, SND_SEQ_QUERY_SUBS_READ);
  snd_seq_query_subscribe_set_index(q, 0);
  if (snd_seq_query_port_subscribers(seq, q) < 0 ||
      snd_seq_query_subscribe_get_num_subs(q) != 1)
    return 0;
  *dest = *snd_seq_query_subscribe_get_addr(q);
  snd_seq_client_info_t *client;
  snd_seq_client_info_alloca(&client);
  if (snd_seq_get_any_client_info(seq, dest->client, client) < 0)
    return 0;
  if (strcmp(snd_seq_client_info_get_name(client), "Ekkya Studio"))
    return 0;
  int tid = snd_seq_client_info_get_pid(client);
  char task[128];
  snprintf(task, sizeof task, "/proc/%d/task/%d", pid, tid);
  if (tid != pid && access(task, F_OK) != 0)
    return 0;
  snd_seq_port_info_t *info;
  snd_seq_port_info_alloca(&info);
  return snd_seq_get_any_port_info(seq, dest->client, dest->port, info) == 0 &&
         !strcmp(snd_seq_port_info_get_name(info), "Ekkya Studio input");
}

int main(int argc, char **argv) {
  if (argc != 2 || atoi(argv[1]) <= 1)
    return 2;
  int pid = atoi(argv[1]);
  char name[80];
  snprintf(name, sizeof name, "!Ekkya-QA-%d", getpid());
  snd_seq_t *seq = NULL;
  if (snd_seq_open(&seq, "default", SND_SEQ_OPEN_OUTPUT, 0) < 0)
    return 3;
  if (snd_seq_set_client_name(seq, name) < 0)
    return 4;
  int port = snd_seq_create_simple_port(
      seq, "Fixture", SND_SEQ_PORT_CAP_READ | SND_SEQ_PORT_CAP_SUBS_READ,
      SND_SEQ_PORT_TYPE_APPLICATION);
  if (port < 0)
    return 5;
  printf("%s:Fixture %d:%d\n", name, snd_seq_client_id(seq), port);
  fflush(stdout);
  unsigned note, velocity;
  while (scanf("%u %u", &note, &velocity) == 2) {
    if (note > 127 || velocity > 127)
      return 6;
    snd_seq_addr_t dest;
    if (!subscriber(seq, port, pid, &dest)) {
      puts("not connected");
    } else {
      snd_seq_event_t event;
      snd_seq_ev_clear(&event);
      snd_seq_ev_set_source(&event, port);
      snd_seq_ev_set_dest(&event, dest.client, dest.port);
      snd_seq_ev_set_direct(&event);
      snd_seq_ev_set_noteon(&event, 0, note, velocity);
      if (snd_seq_event_output_direct(seq, &event) < 0)
        return 7;
      puts("ok");
    }
    fflush(stdout);
  }
  snd_seq_close(seq);
  return 0;
}
