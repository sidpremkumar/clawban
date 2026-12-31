# A relay of your own

The iPhone app reaches your Mac through a small server that both can find, and moves to a direct way when there is one
([ios-connection.md](ios-connection.md)). Clawban has no such server for everybody: you use one of yours. It only passes on what the two ends sealed
between them, so it can read nothing.

One `t4g.nano` is plenty. Two in different parts of the world make it faster when you travel: the phone takes the nearest.
The machine, its public address and its traffic cost money for as long as you keep them; AWS's own pages have the prices.

## You already have one

- **BetterRDP's relay works as it is.** Both apps can use it at once. Go on with [Tell the apps](#tell-the-apps).
- **An instance of yours that runs something else** works as well, if it has Python 3, a fixed public address, and UDP port 4500 is free: go on with
  [Put the relay on it](#put-the-relay-on-it).

## A new instance

You need the AWS command line, signed in. These commands make real things in your account.

Once per account, so that Systems Manager (SSM) may work on the instance. Then nobody needs SSH:

```bash
aws iam create-role --role-name clawban-relay --assume-role-policy-document '{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"ec2.amazonaws.com"},"Action":"sts:AssumeRole"}]}'
```

```bash
aws iam attach-role-policy --role-name clawban-relay --policy-arn arn:aws:iam::aws:policy/AmazonSSMManagedInstanceCore
```

```bash
aws iam create-instance-profile --instance-profile-name clawban-relay && aws iam add-role-to-instance-profile --instance-profile-name clawban-relay --role-name clawban-relay
```

Then once per region. Change the region in the first line for another relay, and keep to one terminal, as the later lines use the earlier ones:

```bash
export AWS_REGION=us-east-1
```

```bash
GROUP=$(aws ec2 create-security-group --group-name clawban-relay --description "Clawban relay, UDP 4500" --query GroupId --output text) && aws ec2 authorize-security-group-ingress --group-id "$GROUP" --protocol udp --port 4500 --cidr 0.0.0.0/0
```

```bash
INSTANCE=$(aws ec2 run-instances --instance-type t4g.nano --image-id resolve:ssm:/aws/service/ami-amazon-linux-latest/al2023-ami-kernel-default-arm64 --security-group-ids "$GROUP" --iam-instance-profile Name=clawban-relay --metadata-options HttpTokens=required --tag-specifications 'ResourceType=instance,Tags=[{Key=Name,Value=clawban-relay}]' --query 'Instances[0].InstanceId' --output text) && aws ec2 wait instance-status-ok --instance-ids "$INSTANCE" && echo "$INSTANCE"
```

The address has to stay the same, as the apps remember it:

```bash
ADDRESS=$(aws ec2 allocate-address --query AllocationId --output text) && aws ec2 associate-address --instance-id "$INSTANCE" --allocation-id "$ADDRESS" && aws ec2 describe-addresses --allocation-ids "$ADDRESS" --query 'Addresses[0].PublicIp' --output text
```

The security group is open to everybody on that one UDP port, since a phone may come from anywhere. The relay passes on only what comes from two sides
with the same 16-byte token, and it answers nobody with more than one byte beyond what they sent.

## Put the relay on it

The instance needs an instance profile with `AmazonSSMManagedInstanceCore`, as made above. This lists those that SSM can work on:

```bash
aws ssm describe-instance-information --query 'InstanceInformationList[].[InstanceId,PingStatus,PlatformName]' --output table
```

From the top of this repo, with your instance and region:

```bash
blood/link/relay/relay.sh install i-0123456789abcdef0 us-east-1
```

It sends [`relay.py`](../blood/link/relay/relay.py) and [its service](../blood/link/relay/clawban-relay.service) with `aws ssm send-command`, starts it, and has it start again with
the machine. The same command puts a newer one there. It says `active` when all is well. Then ask it from your Mac, with its public address:

```bash
blood/link/relay/relay.sh check 203.0.113.7
```

## Tell the apps

1. **On the Mac:** Settings → iPhone → Relays. Enter `203.0.113.7:4500`, and more than one with commas between them.
2. **On the iPhone:** nothing, if you pair it now, as the code has the relays in it. A paired phone hears of a change the next time it connects.
3. **If the phone can't connect any more**, because the only relay it knew has another address: gear → Your Mac → Relays, and enter the new one there.

Your Mac waits at every relay in its list, so one that only the phone knows helps nobody.

## Look after it

| | |
| --- | --- |
| Does it run, and what does it say? | `blood/link/relay/relay.sh status INSTANCE REGION` |
| Follow its log | `aws ssm start-session --region REGION --target INSTANCE --document-name AWS-StartInteractiveCommand --parameters command='journalctl -fu clawban-relay'` (needs AWS's Session Manager plugin) |
| Take it off, and keep the instance | `blood/link/relay/relay.sh remove INSTANCE REGION` |

Its log has the first bytes of tokens and the public addresses of your Mac and phone, and nothing of what they say.

When you no longer want the instance, end it in the EC2 console and **release its address there too**: an address that belongs to no machine still costs money.

## When it doesn't work

| What you see | Look at |
| --- | --- |
| `check` gets no answer | The security group lets in UDP 4500, not TCP. `status` says `active`. The address is the public one |
| `install`: SSM didn't take the command | The instance is running and has the instance profile. After you attached it, SSM needs a few minutes |
| `install`: something else uses UDP port 4500 | Often BetterRDP's relay. Clawban can use that one |
| The relay answers and the phone doesn't connect | Clawban is open on the Mac, the Mac is awake, and both have the same relay in their lists |
