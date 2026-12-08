type sample struct {
}

func Newsample() *sample {
	p := &sample{}
	setDefaults(p)
	return p
}

func (this *sample) Run(from any) any {
	var is any = from
	return is
}
